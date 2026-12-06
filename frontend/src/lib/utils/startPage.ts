import { navPrefs } from '$states/navPrefs.svelte';

const LAUNCHED_KEY = 'ps:launched';

/**
 * The page to open instead of `/` on app launch, or null. Applies once per
 * browser tab / app window (sessionStorage), only when the launch URL is the
 * bare root, and never over a `?path=` restore: a deep link, a reload or a
 * click on Home always lands where it says.
 */
export function launchStartPage(url: URL, storage: Storage = sessionStorage): string | null {
	if (storage.getItem(LAUNCHED_KEY)) return null;
	storage.setItem(LAUNCHED_KEY, '1');
	if (url.pathname !== '/' || url.searchParams.get('path')) return null;
	const start = navPrefs.startPage;
	return start && start !== '/' ? start : null;
}
