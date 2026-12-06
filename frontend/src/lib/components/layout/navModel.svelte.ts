import { page } from '$app/state';
import { PUBLIC_DESKTOP_MODE } from '$env/static/public';
import { desktopChrome } from '$lib/utils/platform';
import { getAppState } from '$states';
import { navPrefs } from '$states/navPrefs.svelte';
import { createNavActions } from './navActions.svelte';
import {
	activeNavId,
	isTitleBarAction,
	navGroups,
	navItems,
	type NavAction,
	type NavContext,
	type NavGroup,
	type NavItem
} from './navItems';

/**
 * What the sidebar, the phone drawer and the home dashboard all need from the
 * nav definition: one place decides which entries show, which is active, and
 * what an action does, so the three never drift apart. Call during component
 * initialization (it reads context).
 */
export function createNavModel(options: { expanded?: () => boolean } = {}) {
	const appState = getAppState();
	const actions = createNavActions();
	const desktop = PUBLIC_DESKTOP_MODE === 'true';

	const ctx = $derived<NavContext>({
		appState,
		desktop,
		expanded: options.expanded?.() ?? true,
		titleBar: desktopChrome()
	});
	const activeTile = $derived(activeNavId(page.url.pathname, ctx));

	function available(item: NavItem): boolean {
		return item.visible?.(ctx) ?? true;
	}

	/** Entries of one group the sidebar shows: available and not hidden by the user. */
	function tilesForGroup(group: NavGroup): NavItem[] {
		return navItems.filter(
			(item) =>
				item.section === 'tiles' &&
				item.group === group &&
				available(item) &&
				!navPrefs.isHidden(item.id)
		);
	}

	/** Every page this build offers, hidden ones included (home dashboard, customize dialog). */
	function allTiles(): NavItem[] {
		return navItems.filter((item) => item.section === 'tiles' && available(item));
	}

	function actionItems(): NavItem[] {
		return navItems.filter(
			(item) =>
				(item.section === 'header' || item.section === 'footer') &&
				item.id !== 'menu' &&
				available(item) &&
				!(ctx.titleBar && isTitleBarAction(item.id))
		);
	}

	function hrefFor(item: NavItem): string | undefined {
		return typeof item.href === 'string' ? item.href : item.href?.(ctx);
	}

	// Leaving a section flushes pending edits to the backend.
	function onNavigate(item: NavItem): void {
		if (item.id === activeTile || !appState.saveFile) return;
		appState.saveState().catch((error) => {
			console.error('Error saving state on navigate:', error);
		});
	}

	function runAction(action: NavAction): void {
		switch (action) {
			case 'save':
				actions.save();
				break;
			case 'eject':
				void actions.eject();
				break;
			case 'open-folder':
				void actions.openFolder();
				break;
			case 'settings':
				void actions.settings();
				break;
		}
	}

	return {
		get ctx() {
			return ctx;
		},
		get activeTile() {
			return activeTile;
		},
		groups: navGroups,
		tilesForGroup,
		allTiles,
		actionItems,
		hrefFor,
		onNavigate,
		runAction
	};
}

export type NavModel = ReturnType<typeof createNavModel>;
