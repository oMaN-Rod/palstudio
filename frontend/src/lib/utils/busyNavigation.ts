import { goto as svelteGoto } from '$app/navigation';
import { page } from '$app/state';
import { localizedPath, siteLocales } from '$lib/i18n/routingConfig.js';

type Goto = (url: string, opts?: { replaceState?: boolean }) => Promise<void>;

// Where the user was when a long operation (loading, saving, downloading)
// put up the `/loading` screen. The operation's reply sends them back here
// instead of to a fixed page, so loading a save from the map, saving from the
// palbox or cancelling a file picker never moves anyone somewhere they did
// not ask to go.
let returnTo: string | null = null;

// Pages that exist to start a load; finishing one there moves on to the
// loaded save's overview rather than back to the same picker. `/signal` is
// where a remote browser picks the desktop's save.
const LOAD_ENTRY_PATHS = new Set([
	'/',
	'/upload',
	'/loading',
	'/signal',
	...siteLocales.map((locale) => localizedPath('/', locale))
]);

function here(): string {
	return `${page.url.pathname}${page.url.search}`;
}

/** Puts up the working screen, remembering the page to come back to. */
export async function showBusy(goto: Goto = svelteGoto): Promise<void> {
	if (page.url.pathname !== '/loading') returnTo = here();
	await goto('/loading');
}

/** The remembered page, if any; does not clear it. */
export function busyReturnTo(): string | null {
	return returnTo;
}

/** Forgets the remembered page (tests, and replies that must not return). */
export function clearBusyReturn(): void {
	returnTo = null;
}

/**
 * Leaves the working screen for the remembered page, or `fallback` when there
 * is none. Only acts while the working screen is showing: a reply that lands
 * after the user already navigated elsewhere must not drag them back.
 */
export async function leaveBusy(fallback: string, goto: Goto = svelteGoto): Promise<void> {
	const target = returnTo ?? fallback;
	returnTo = null;
	if (page.url.pathname !== '/loading') return;
	await goto(target, { replaceState: true });
}

/**
 * Where a freshly loaded save should open: the page the load started from,
 * unless that page was only a way to start loading (home, upload), in which
 * case the save's overview.
 */
export function afterLoadTarget(origin: string | null): string {
	if (!origin) return '/overview';
	const path = origin.split('?')[0].replace(/\/+$/, '') || '/';
	if (LOAD_ENTRY_PATHS.has(path)) return '/overview';
	return origin;
}
