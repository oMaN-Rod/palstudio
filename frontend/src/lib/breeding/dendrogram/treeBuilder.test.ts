import { describe, expect, it } from 'vitest';

import type { BreedablePal, Chain, DirectResultItem } from '../types';
import { computeLayout } from './layouts';
import { chainToTree, directToTreeNode } from './treeBuilder';

const palMap = new Map<string, BreedablePal>();

const direct = (parent_a: string, parent_b: string, child: string): DirectResultItem => ({
	parent_a,
	parent_b,
	child,
	child_display: child,
	child_icon: null,
	child_gender_prob: null,
	combo_type: 'formula'
});

function collectIds(node: ReturnType<typeof directToTreeNode>): string[] {
	const ids: string[] = [];
	const walk = (n: typeof node) => {
		ids.push(n.id);
		n.parents?.forEach(walk);
	};
	walk(node);
	return ids;
}

describe('directToTreeNode', () => {
	it('gives distinct ids to distinct parents', () => {
		const ids = collectIds(directToTreeNode(direct('Anubis', 'Penking', 'Anubis'), palMap));
		expect(new Set(ids).size).toBe(ids.length);
	});

	// A self-pair with both parents sharing one id would collapse in the layout
	// index, resolving both links to the same positioned node.
	it('gives distinct ids to a self-pair', () => {
		const ids = collectIds(directToTreeNode(direct('Anubis', 'Anubis', 'Anubis'), palMap));
		expect(new Set(ids).size).toBe(ids.length);
	});

	it('draws a separate connector to each parent of a self-pair', () => {
		const tree = directToTreeNode(direct('Anubis', 'Anubis', 'Anubis'), palMap);
		const { nodes, links, index } = computeLayout(tree, 'dendrogram');

		expect(nodes).toHaveLength(3);
		expect(index.size).toBe(3);
		expect(links).toHaveLength(2);
		expect(links[0].target.node.id).not.toBe(links[1].target.node.id);
		expect(links[0].path).not.toBe(links[1].path);
	});
});

describe('chainToTree estimates', () => {
	// Lamball (M) + Chikipi (F) → Teafant, priced by the solver.
	const chain: Chain = {
		target: 'Ganesha',
		generations: 1,
		steps: [
			{
				parent_a: 'SheepBall',
				parent_b: 'ChickenPal',
				child: 'Ganesha',
				inherited_passives: ['Legend', '(Random)'],
				gender_feasible: true,
				parent_a_source: 0,
				parent_b_source: 1,
				parent_a_gender: 'Male',
				parent_b_gender: 'Female',
				child_gender: 'Female',
				chance: 0.42,
				expected_eggs: 6,
				seconds: 4200
			}
		],
		final_passives: ['Legend', '(Random)'],
		sources: [
			{
				type: 'selected',
				pal: 'SheepBall',
				display: 'Lamball',
				gender: 'Wildcard',
				passives: ['Legend']
			},
			{
				type: 'selected',
				pal: 'ChickenPal',
				display: 'Chikipi',
				gender: 'Wildcard',
				passives: ['Runner']
			}
		],
		gender_feasible: true,
		matched_passives: ['Legend']
	};

	it('carries the step estimate and the genders the plan settled onto the nodes', () => {
		const root = chainToTree(chain, new Map());
		expect(root.isBred).toBe(true);
		// The child has to be hatched female for the next step; the parents' own
		// badges said "any", the plan says which.
		expect(root.gender).toBe('Female');
		expect(root.estimate).toEqual({ chance: 0.42, expectedEggs: 6, seconds: 4200 });
		expect(root.parents?.map((p) => p.gender)).toEqual(['Male', 'Female']);
		expect(root.parents?.every((p) => p.estimate === undefined)).toBe(true);
	});

	it('leaves the estimate off when the backend did not price the step', () => {
		const legacy: Chain = {
			...chain,
			steps: [
				{ ...chain.steps[0], chance: undefined, expected_eggs: undefined, seconds: undefined }
			]
		};
		expect(chainToTree(legacy, new Map()).estimate).toBeUndefined();
	});
});
