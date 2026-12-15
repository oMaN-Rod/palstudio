import { describe, expect, it } from 'vitest';
import { resolvePalModelKey } from '../map/scene/pal/palModelKey';
import { skinsFor } from './skinPreview';
import models from '../../../../../data/json/pal_meshes.json';
import skins from '../../../../../data/json/pal_skins.json';
import pals from '../../../../../data/json/pals.json';

describe('Palworld 1.1 appearance catalog', () => {
	it('offers the alternate Astralym model without making it an unlockable skin', () => {
		const form = skinsFor('WorldTreeDragon').find((entry) => entry.id === 'WorldTreeDragon_Form2');
		expect(form?.image).toBeTruthy();
		expect(models.worldtreedragon_form2.triangles).toBeGreaterThan(0);
		expect(skins).not.toHaveProperty('WorldTreeDragon_Form2');
	});

	it('maps every selectable skin to a portrait, a target and a shipped mesh', () => {
		const roster = new Set(Object.keys(pals).map((key) => key.toLowerCase()));
		expect(Object.keys(skins)).toHaveLength(50);
		for (const [id, { target, model }] of Object.entries(skins)) {
			expect(roster.has(target.toLowerCase()), id).toBe(true);
			expect(skinsFor(target).find((skin) => skin.id === id)?.image, id).toBeTruthy();
			expect(resolvePalModelKey(id, (key) => Object.hasOwn(models, key)), id).toBe(model);
		}
	});
});
