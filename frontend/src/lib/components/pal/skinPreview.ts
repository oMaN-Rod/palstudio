import astralymFormTwo from '$lib/assets/img/t_worldtreedragon_form2_icon_normal.webp';
import skins from '../../../../../data/json/pal_skins.json';

const icons = import.meta.glob<string>('$lib/assets/img/*skin*_icon_normal.webp', {
	eager: true,
	query: '?url',
	import: 'default'
});

const variants = Object.entries(skins).map(([id, { target, icon }]) => ({
	id,
	target: target.toLowerCase(),
	image: Object.entries(icons).find(([path]) => path.endsWith('/' + icon + '.webp'))?.[1]
}));

// Astralym's second form is referenced directly by the character blueprint.
// It has no skin ID and must stay out of the game's unlockable skin table.
variants.push({
	id: 'WorldTreeDragon_Form2',
	target: 'worldtreedragon',
	image: astralymFormTwo
});

export function skinsFor(character: string) {
	const key = character
		.toLowerCase()
		.replace(/^(boss|predator|summon|raid|police|quest_farmer03)_/, '')
		.replace(/_quest_.+$/, '');
	return variants.filter((skin) => skin.target === key);
}
