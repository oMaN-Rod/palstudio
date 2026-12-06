import { persistedState } from 'svelte-persisted-state';

export type LoaderStyle = 'chillet' | 'spinner';

/**
 * Which loading indicator `<Spinner>` draws: the 3D Chillet head
 * (ChilletLoader) or the simple spinning icon. Purely visual, so like the
 * theme it is local UI state, persisted to localStorage and toggled from the
 * settings modal's Appearance tab.
 */
export const loaderStyle = persistedState<LoaderStyle>('ps-loader-style', 'chillet');
