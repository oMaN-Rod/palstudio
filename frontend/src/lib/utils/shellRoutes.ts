function matchesRoute(pathname: string, routes: readonly string[]): boolean {
	return routes.some((route) => pathname === route || pathname.startsWith(`${route}/`));
}

// Pages that show nothing useful without a loaded save, on every build. They
// are never redirected away from: the root layout renders the "open a save"
// gate in their place, so the URL (and the back button) stays where the user
// put it, and loading a save from the gate lands them on the page they asked
// for.
export const SAVE_ONLY_ROUTES = ['/edit', '/registry', '/gps', '/overview', '/debug'] as const;

// The browser-only build additionally gates pages whose backend it lacks or
// stubs (UPS and blueprints need the real database, servers a host). `/editor`
// is deliberately absent: the raw editor reads and writes a single `.sav` on
// its own, so it works in the public shell with no save loaded.
export const SAVE_REQUIRED_ROUTES = [
	...SAVE_ONLY_ROUTES,
	'/ups',
	'/blueprints',
	'/servers'
] as const;

export function isSaveRequiredRoute(pathname: string): boolean {
	return matchesRoute(pathname, SAVE_REQUIRED_ROUTES);
}

/** Whether `pathname` shows the "open a save" gate instead of its page. */
export function needsSaveGate(pathname: string, publicShell: boolean): boolean {
	return matchesRoute(pathname, publicShell ? SAVE_REQUIRED_ROUTES : SAVE_ONLY_ROUTES);
}

export const FULL_BLEED_ROUTES = ['/', '/map'] as const;

export function isFullBleedRoute(pathname: string): boolean {
	return FULL_BLEED_ROUTES.some(
		(route) => pathname === route || (route !== '/' && pathname.startsWith(`${route}/`))
	);
}

export function isPublicShell(webBuild: boolean, saveFile: unknown, remoteActive = false): boolean {
	return webBuild && !saveFile && !remoteActive;
}

// Browsing the map loads no save and touches no filesystem API, so the compat
// notice has nothing to warn about here. It also renders as a fixed, near
// full-width card that covers the map's own controls on a phone — the one place
// the map is explicitly meant to be used.
export const COMPAT_EXEMPT_ROUTES = ['/map'] as const;

export function isCompatExemptRoute(pathname: string): boolean {
	return matchesRoute(pathname, COMPAT_EXEMPT_ROUTES);
}

export function isPipWindow(url: URL): boolean {
	if (url.searchParams.get('pip') !== '1') return false;
	return (url.pathname.replace(/\/+$/, '') || '/').endsWith('/map');
}

// What `/` renders. The public web build without a save keeps the marketing
// landing page (it is also palstudio.app's front door); every other case gets
// the home dashboard. `/` never redirects on its own: the start-page
// preference (see startPage.svelte.ts) is the user's choice, not a rule.
export type HomeView = 'landing' | 'dashboard';

export function homeView(publicShell: boolean): HomeView {
	return publicShell ? 'landing' : 'dashboard';
}

export type ShellNav = 'public' | 'drawer' | 'sidebar';

/** Order matters: the public shell wins over the phone drawer at every width. */
export function shellNav(publicShell: boolean, phone: boolean): ShellNav {
	if (publicShell) return 'public';
	return phone ? 'drawer' : 'sidebar';
}
