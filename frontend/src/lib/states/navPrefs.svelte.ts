import { persistedState } from 'svelte-persisted-state';

// The user's own say over the navigation, kept in this browser (or the
// desktop app's webview): which sidebar entries they hide, and which page the
// app opens on. Both are presentation only. A hidden page is still reachable
// by its URL and from the home dashboard's "all pages" list, and the start page
// is applied once per app launch, never when the user clicks Home.

/** Entries that cannot be hidden, so the user can always get back. */
export const ALWAYS_SHOWN_NAV_IDS = ['home'] as const;

/** `'/'` means the home dashboard. */
export const DEFAULT_START_PAGE = '/';

const hidden = persistedState<string[]>('nav.hidden', []);
const startPage = persistedState<string>('nav.startPage', DEFAULT_START_PAGE);

export const navPrefs = {
	get hidden(): readonly string[] {
		return hidden.current;
	},

	isHidden(id: string): boolean {
		if ((ALWAYS_SHOWN_NAV_IDS as readonly string[]).includes(id)) return false;
		return hidden.current.includes(id);
	},

	setHidden(id: string, hide: boolean): void {
		if ((ALWAYS_SHOWN_NAV_IDS as readonly string[]).includes(id)) return;
		const rest = hidden.current.filter((candidate) => candidate !== id);
		hidden.current = hide ? [...rest, id] : rest;
	},

	get startPage(): string {
		return startPage.current || DEFAULT_START_PAGE;
	},

	set startPage(path: string) {
		startPage.current = path.startsWith('/') ? path : DEFAULT_START_PAGE;
	},

	reset(): void {
		hidden.current = [];
		startPage.current = DEFAULT_START_PAGE;
	}
};
