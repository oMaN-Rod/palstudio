/** What the solver predicts for one breeding step. Absent before the effort model. */
export interface StepEstimate {
	/** Per-egg odds of the step's wanted passives and IVs (0..1). */
	chance?: number;
	/** Eggs the step averages, the child's needed gender included. */
	expectedEggs?: number;
	/** Expected seconds for this step alone. */
	seconds?: number;
}

export interface TreeNode {
	id: string;
	tribe: string;
	display: string;
	character_id: string;
	gender?: string | null;
	passives: string[];
	sourceType?: 'owned' | 'selected' | 'wild';
	isBred: boolean;
	isTarget?: boolean;
	stepIndex?: number;
	estimate?: StepEstimate;
	parents: [TreeNode, TreeNode] | null;
}

export type NodeSelectCallback = (node: TreeNode | null) => void;
export type NodeHoverCallback = (
	node: TreeNode | null,
	screenX: number,
	screenY: number
) => void;
