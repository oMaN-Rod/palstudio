import { browser } from '$app/environment';
import { goto } from '$app/navigation';
import { page } from '$app/state';

/**
 * A page's tab (or similar view switch) kept in the URL's query string, so
 * every view has an address: it survives a reload, can be linked or
 * bookmarked, and Back returns to it. Read `.current`; assigning it rewrites
 * the query in place (replaceState, no scroll or focus jump). The default
 * value keeps a clean URL with no parameter. Prerendering never reads the
 * query (SvelteKit forbids it there), so prerendered pages render the default.
 */
export function queryParam<T extends string>(name: string, allowed: readonly T[], fallback: T) {
	// The picked value shows at once, before the navigation that writes it to
	// the URL lands; it stands only while the URL is still the one it was picked
	// on, so Back and links always win afterwards.
	let picked = $state<{ value: T; on: string } | null>(null);
	return {
		get current(): T {
			if (!browser) return fallback;
			if (picked && picked.on === page.url.search) return picked.value;
			const value = page.url.searchParams.get(name);
			return value !== null && (allowed as readonly string[]).includes(value)
				? (value as T)
				: fallback;
		},
		set current(value: T) {
			if (!browser) return;
			const url = new URL(page.url);
			if (value === fallback) url.searchParams.delete(name);
			else url.searchParams.set(name, value);
			if (url.search === page.url.search) {
				picked = null;
				return;
			}
			const on = page.url.search;
			picked = { value, on };
			void Promise.resolve(
				goto(url, { replaceState: true, keepFocus: true, noScroll: true })
			).finally(() => {
				// Landed: the URL now carries the value. Still on the old URL means the
				// navigation went nowhere; keep showing the pick.
				if (picked?.on === on && page.url.search !== on) picked = null;
			});
		}
	};
}
