import { describe, expect, it, vi } from 'vitest';
import type { Base, Player } from '$types';
import { buildContextMenu, type MenuActions, type MenuEntry } from './contextMenuModel';

function actions(overrides: Partial<MenuActions> = {}): MenuActions {
	return {
		saveLoaded: true,
		placing: false,
		guilds: [
			{ id: 'g1', name: 'Home Guild' },
			{ id: 'g2', name: 'Other Guild' }
		],
		blueprints: [{ id: 'bp1', name: 'Yacht', structures: 120 }],
		focus: vi.fn(),
		copy: vi.fn(),
		gameCoords: (w) => ({ x: Math.round(w.x / 100), y: Math.round(w.y / 100) }),
		moveBase: vi.fn(),
		deleteBase: vi.fn(),
		exportBase: vi.fn(),
		placeBlueprintAt: vi.fn(),
		importBlueprintAt: vi.fn(),
		moveGhostTo: vi.fn(),
		deletePlayer: vi.fn(),
		...overrides
	};
}

const base = { id: 'b1', name: 'Camp' } as Base;
const player = { uid: 'p1', nickname: 'Zoe', level: 30 } as Player;
const at = { point: { x: 10, y: 10 }, world: { x: 1000, y: 2000 } };

function entries(sections: ReturnType<typeof buildContextMenu>): MenuEntry[] {
	return sections.flatMap((s) => s.entries);
}

describe('map context menu', () => {
	it('offers every other guild, never the base’s own, as a move target', () => {
		const a = actions();
		const move = entries(buildContextMenu({ kind: 'base', ...at, base, guildId: 'g1' }, a)).find(
			(e) => e.id === 'move'
		);
		expect(move?.children?.map((c) => c.label)).toEqual(['Other Guild']);
		move?.children?.[0].run?.();
		expect(a.moveBase).toHaveBeenCalledWith(base, { id: 'g2', name: 'Other Guild' });
	});

	it('disables the move when the base’s guild is the only one', () => {
		const a = actions({ guilds: [{ id: 'g1', name: 'Home Guild' }] });
		const move = entries(buildContextMenu({ kind: 'base', ...at, base, guildId: 'g1' }, a)).find(
			(e) => e.id === 'move'
		);
		expect(move?.disabled).toBe(true);
	});

	it('places a library blueprint at the clicked ground point', () => {
		const a = actions();
		const place = entries(buildContextMenu({ kind: 'ground', ...at }, a)).find((e) => e.id === 'place');
		place?.children?.[0].run?.();
		expect(a.placeBlueprintAt).toHaveBeenCalledWith('bp1', at.world);
	});

	it('while placing, the ground menu only moves the ghost', () => {
		const ids = entries(buildContextMenu({ kind: 'ground', ...at }, actions({ placing: true }))).map(
			(e) => e.id
		);
		expect(ids).toContain('move-ghost');
		expect(ids).not.toContain('place');
		expect(ids).not.toContain('import');
	});

	it('without a save, only read-only entries remain', () => {
		const a = actions({
			saveLoaded: false,
			moveBase: undefined,
			deleteBase: undefined,
			exportBase: undefined,
			deletePlayer: undefined
		});
		const ground = entries(buildContextMenu({ kind: 'ground', ...at }, a)).map((e) => e.id);
		expect(ground).toEqual(['focus', 'copy-coords']);
		const forPlayer = entries(buildContextMenu({ kind: 'player', ...at, player }, a)).map((e) => e.id);
		expect(forPlayer).toEqual(['focus', 'copy-coords', 'copy-id']);
	});

	it('puts the destructive entry last and marks it', () => {
		const sections = buildContextMenu({ kind: 'base', ...at, base, guildId: 'g1' }, actions());
		const last = sections.at(-1)?.entries.at(-1);
		expect(last?.id).toBe('delete');
		expect(last?.danger).toBe(true);
	});
});
