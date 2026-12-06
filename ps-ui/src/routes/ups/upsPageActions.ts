// Modal-flow handlers moved verbatim from `+page.svelte`'s script. Each one
// resolves the same module singletons the page used to capture at init, so
// behavior is unchanged; only the location moved.
import { getAppState, getModalState, getPalEditorState, getToastState, getUpsState } from '$states';
import * as m from '$i18n/messages';
import { c } from '$lib/utils/commonTranslations';
import { palsData } from '$lib/data/pals.svelte';
import {
	type AddToCollectionResult,
	type ImportToUpsModalResults,
	type UPSPal
} from '$types';
import {
	AddToCollectionModal,
	EditTagsModal,
	ExportPalModal,
	ImportToUpsModal,
	NukeUpsConfirmModal,
	PalSelectModal
} from '$components/modals';
import { buildNewUpsPal, nicknameOf, toEditorPal } from './upsPageHelpers';

export function handleOpenPal(upsPal: UPSPal): void {
	getPalEditorState().open(toEditorPal(upsPal));
}

export async function deleteSelected() {
	const upsState = getUpsState();
	const modal = getModalState();

	if (upsState.selectedPals.size === 0) return;

	const confirmed = await modal.showConfirmModal({
		title: m.delete_selected_entity({ entity: m.pal({ count: upsState.selectedPals.size }) }),
		message: m.delete_entity_confirm({ entity: m.pal({ count: upsState.selectedPals.size }) }),
		confirmText: m.delete(),
		cancelText: m.cancel()
	});

	if (confirmed) {
		await upsState.deleteSelectedPals();
	}
}

export async function handleImportFromSave() {
	const upsState = getUpsState();
	const modal = getModalState();
	const appState = getAppState();
	const toast = getToastState();

	if (!appState.saveFile) {
		toast.add(m.no_save_loaded(), m.error(), 'error');
		return;
	}

	// @ts-ignore
	const result = await modal.showModal<ImportToUpsModalResults[]>(ImportToUpsModal, {
		title: m.save_file_to_ups(),
		message: m.import_to_ups_message({ pals: c.pals })
	});

	if (!result) return;

	for (const importData of result) {
		const { sourceType, sourceSlot, collectionId, tags, notes, palId, playerId } = importData;

		try {
			await upsState.importFromSave(
				sourceType,
				palId,
				sourceSlot,
				playerId,
				collectionId,
				tags.length > 0 ? tags : undefined,
				notes || undefined
			);

			await upsState.loadAll();
		} catch (error) {
			console.error('Import failed:', error);
			toast.add(m.import_failed(), m.error(), 'error');
		}
	}
}

export async function handleBulkEditTags() {
	const upsState = getUpsState();
	const modal = getModalState();
	const toast = getToastState();

	if (upsState.selectedPals.size === 0) return;

	const selectedPalIds = Array.from(upsState.selectedPals);
	const selectedUpsPals = upsState.pals.filter((pal) => selectedPalIds.includes(pal.id));

	// @ts-ignore
	const result = await modal.showModal<string[]>(EditTagsModal, {
		title: m.edit_tags_for_pals({
			pals: m.pal({ count: selectedUpsPals.length }),
			count: selectedUpsPals.length
		}),
		pals: selectedUpsPals
	});

	if (result) {
		for (const palId of selectedPalIds) {
			await upsState.updatePal(palId, { tags: result });
		}

		await upsState.loadPals();
		toast.add(
			m.updated_tags_for_pals({
				pals: m.pal({ count: selectedUpsPals.length }),
				count: selectedPalIds.length
			}),
			m.success(),
			'success'
		);
	}
}

export async function handleBulkAddToCollection() {
	const upsState = getUpsState();
	const modal = getModalState();
	const toast = getToastState();

	if (upsState.selectedPals.size === 0) return;

	const selectedPalIds = Array.from(upsState.selectedPals);
	const selectedUpsPals = upsState.pals.filter((pal) => selectedPalIds.includes(pal.id));

	// @ts-ignore
	const result = await modal.showModal<AddToCollectionResult>(AddToCollectionModal, {
		title: m.manage_collection_for_pals({
			pals: m.pal({ count: selectedUpsPals.length }),
			count: selectedUpsPals.length
		}),
		pals: selectedUpsPals
	});

	if (result) {
		const collectionId = result.removeFromCollection ? undefined : result.collectionId;

		for (const palId of selectedPalIds) {
			await upsState.updatePal(palId, { collection_id: collectionId });
		}

		await upsState.loadAll();

		if (result.removeFromCollection) {
			toast.add(
				m.removed_pals_from_collections({
					pals: m.pal({ count: selectedPalIds.length }),
					count: selectedPalIds.length
				}),
				m.success(),
				'success'
			);
		} else {
			toast.add(
				m.moved_pals_to_collection({
					pals: m.pal({ count: selectedPalIds.length }),
					count: selectedPalIds.length
				}),
				m.success(),
				'success'
			);
		}
	}
}

export async function handleBulkExport() {
	const upsState = getUpsState();
	const modal = getModalState();
	const toast = getToastState();

	if (upsState.selectedPals.size === 0) return;

	const selectedPalIds = Array.from(upsState.selectedPals);
	const selectedUpsPals = upsState.pals.filter((pal) => selectedPalIds.includes(pal.id));

	// @ts-ignore
	const result = await modal.showModal<{ target: string; playerId?: string }>(ExportPalModal, {
		title: m.export_pals({
			pals: m.pal({ count: selectedUpsPals.length }),
			count: selectedUpsPals.length
		}),
		pals: selectedUpsPals
	});

	if (result) {
		let successCount = 0;
		const errors = [];

		for (const palId of selectedPalIds) {
			const target = result.target as 'pal_box' | 'dps' | 'gps';
			try {
				await upsState.exportPal(palId, target, result.playerId);
				successCount++;
			} catch (error) {
				console.error(`Failed to export pal ${palId}:`, error);
				errors.push(`Pal ${palId}: ${error}`);
			}
		}

		if (successCount > 0) {
			toast.add(
				m.successfully_exported_pals({
					pals: m.pal({ count: selectedPalIds.length }),
					count: successCount,
					total: selectedPalIds.length
				}),
				m.success(),
				'success'
			);
		}

		if (errors.length > 0) {
			console.error('Export errors:', errors);
			toast.add(
				m.failed_export_pals({
					pals: m.pal({ count: selectedPalIds.length }),
					count: errors.length
				}),
				m.warning(),
				'warning'
			);
		}
	}
}

export async function handleClonePal(upsPal: UPSPal) {
	const modal = getModalState();
	const upsState = getUpsState();

	const confirmed = await modal.showConfirmModal({
		title: m.clone_selected_pal({ pal: c.pal }),
		message: m.clone_pal_to_entity({ pal: nicknameOf(upsPal), entity: c.universalPalStorage }),
		confirmText: m.clone_selected_pal({ pal: '' }),
		cancelText: m.cancel()
	});

	if (confirmed) {
		await upsState.clonePal(upsPal.id);
	}
}

export async function handleExportPal(upsPal: UPSPal) {
	const modal = getModalState();
	const upsState = getUpsState();
	const toast = getToastState();

	// @ts-ignore
	const result = await modal.showModal<{ target: string; playerId?: string }>(ExportPalModal, {
		title: m.export_pals({ pals: c.pal, count: 1 }),
		pals: [upsPal]
	});

	if (!result) return;

	const target = result.target as 'pal_box' | 'dps' | 'gps';
	try {
		await upsState.exportPal(upsPal.id, target, result.playerId);
		toast.add(
			m.successfully_cloned_pal_to_entity({
				pal: nicknameOf(upsPal),
				entity: result.target.toUpperCase()
			}),
			m.success(),
			'success'
		);
	} catch (error) {
		console.error('Export failed:', error);
		toast.add(m.import_failed(), m.error(), 'error');
	}
}

export async function handleAddPalToCollection(upsPal: UPSPal) {
	const modal = getModalState();
	const upsState = getUpsState();

	// @ts-ignore
	const result = await modal.showModal<AddToCollectionResult>(AddToCollectionModal, {
		title: m.add_to_collection(),
		pals: [upsPal]
	});

	if (!result) return;

	const collectionId = result.removeFromCollection ? undefined : result.collectionId;
	await upsState.updatePal(upsPal.id, { collection_id: collectionId });
	await upsState.loadAll();
}

export async function handleEditPalTags(upsPal: UPSPal) {
	const modal = getModalState();
	const upsState = getUpsState();

	// @ts-ignore
	const result = await modal.showModal<string[]>(EditTagsModal, {
		title: m.edit_entity({ entity: c.tags }),
		pals: [upsPal]
	});

	if (!result) return;

	await upsState.updatePal(upsPal.id, { tags: result });
	await upsState.loadAll();
}

export async function handleDeletePal(upsPal: UPSPal) {
	const modal = getModalState();
	const upsState = getUpsState();

	const confirmed = await modal.showConfirmModal({
		title: m.delete_entity({ entity: c.pal }),
		message: m.delete_entity_by_name_confirm({ name: nicknameOf(upsPal) }),
		confirmText: m.delete(),
		cancelText: m.cancel()
	});

	if (confirmed) {
		await upsState.deletePals([upsPal.id]);
	}
}

export async function handleNukeUps() {
	const modal = getModalState();
	const upsState = getUpsState();
	const toast = getToastState();

	try {
		// @ts-ignore
		const confirmed = await modal.showModal<boolean>(NukeUpsConfirmModal, {
			totalPals: upsState.pagination.totalCount
		});

		if (!confirmed) {
			return;
		}

		const result = await upsState.nukeAllPals();

		if (result.success) {
			if (result.deletedCount > 0) {
				toast.add(
					m.successfully_deleted_entity({
						pals: c.pals,
						count: result.deletedCount,
						entity: m.universal_pal_storage({ pal: c.pal })
					}),
					m.success(),
					'success'
				);
			} else {
				toast.add(m.ups_already_empty(), m.info(), 'info');
			}
		} else {
			toast.add(m.failed_nuke_ups(), m.error(), 'error');
		}
	} catch (error) {
		console.error('Error during nuke operation:', error);
		toast.add(m.error_nuke_operation(), m.error(), 'error');
	}
}

export async function handleAddPal() {
	const modal = getModalState();
	const appState = getAppState();
	const toast = getToastState();

	// @ts-ignore
	const result = await modal.showModal<[string, string] | undefined>(PalSelectModal, {
		title: m.add_new_pal_to_entity({
			entity: m.universal_pal_storage({ pal: c.pal })
		})
	});

	if (!result) return;

	const [selectedPal, nickname] = result;
	const palData = palsData.getByKey(selectedPal);

	if (!palData) {
		toast.add(m.failed_get_pal_data(), m.error(), 'error');
		return;
	}

	try {
		const newPal = buildNewUpsPal(selectedPal, nickname, palData);

		appState.addNewUpspal(newPal);
	} catch (error) {
		console.error('Failed to create new pal:', error);
		toast.add(m.failed_create_pal(), m.error(), 'error');
	}
}
