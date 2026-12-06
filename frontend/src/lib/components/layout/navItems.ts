import { browser } from '$app/environment';
import * as m from '$i18n/messages';
import { getRemoteMode } from '$lib/signal/remoteMode.svelte';
import { getWebSignalSession } from '$lib/signal/webSession';
import { c } from '$lib/utils/commonTranslations';
import { layout } from '$lib/utils/layout.svelte';
import { isWebBuild } from '$lib/utils/platform';
import { getSignalState, type AppState } from '$states';

export type NavSection = 'header' | 'tiles' | 'footer';

export type NavGroup = 'main' | 'save' | 'tools' | 'host' | 'help';

export type NavAction = 'toggle-expanded' | 'save' | 'eject' | 'open-folder' | 'settings';

export type NavBadge = 'armed' | 'connected' | 'remote';

export type NavContext = {
	appState: AppState;
	desktop: boolean;
	expanded: boolean;
	/** True when the custom title bar is mounted and owns the relocated actions. */
	titleBar: boolean;
};

export type NavItem = {
	id: string;
	section: NavSection;
	group?: NavGroup;
	/** Iconify icon name, e.g. `tabler:map`. */
	icon: (ctx: NavContext) => string;
	label?: () => string;
	/** One line for the home dashboard's page list. */
	description?: () => string;
	title?: () => string;
	/** The page shows the "open a save" gate until a save is loaded. */
	needsSave?: boolean;
	href?: string | ((ctx: NavContext) => string);
	action?: NavAction;
	visible?: (ctx: NavContext) => boolean;
	badge?: (ctx: NavContext) => NavBadge | null;
};

// Labels are functions, not strings, so a locale switch re-reads them.
export const navGroups: { id: NavGroup; label: () => string }[] = [
	{ id: 'main', label: () => m.nav_group_main() },
	{ id: 'save', label: () => m.nav_group_save() },
	{ id: 'tools', label: () => m.tools() },
	{ id: 'host', label: () => m.nav_group_host() },
	{ id: 'help', label: () => m.nav_group_help() }
];

export const navItems: NavItem[] = [
	{
		id: 'menu',
		section: 'header',
		icon: (ctx) => (ctx.expanded ? 'tabler:chevrons-left' : 'tabler:chevrons-right'),
		label: () => m.menu(),
		title: () => m.toggle_entity({ entity: m.menu() }),
		action: 'toggle-expanded'
	},
	{
		id: 'save',
		section: 'header',
		icon: () => 'tabler:device-floppy',
		label: () => c.save,
		action: 'save',
		// A remote session's save lives on the desktop host, so it saves the same way.
		visible: (ctx) => Boolean(ctx.appState.saveFile) && (ctx.desktop || getRemoteMode().active)
	},
	{
		id: 'eject',
		section: 'header',
		icon: () => 'tabler:circle-x',
		label: () => m.eject(),
		action: 'eject',
		visible: (ctx) => Boolean(ctx.appState.saveFile)
	},
	{
		id: 'home',
		section: 'tiles',
		group: 'main',
		icon: () => 'tabler:home',
		label: () => m.nav_home(),
		description: () => m.nav_desc_home(),
		href: '/'
	},
	{
		id: 'map',
		section: 'tiles',
		group: 'main',
		icon: () => 'tabler:map',
		label: () => m.map(),
		description: () => m.nav_desc_map(),
		href: '/map'
	},
	{
		id: 'breeding',
		section: 'tiles',
		group: 'main',
		icon: () => 'tabler:flask',
		label: () => m.breeding(),
		description: () => m.nav_desc_breeding(),
		href: '/breeding'
	},
	{
		id: 'presets',
		section: 'tiles',
		group: 'main',
		icon: () => 'tabler:file-like',
		label: () => c.presets,
		description: () => m.nav_desc_presets(),
		href: '/presets'
	},
	{
		id: 'overview',
		section: 'tiles',
		group: 'save',
		icon: () => 'tabler:layout-grid',
		label: () => m.overview(),
		description: () => m.nav_desc_overview(),
		href: '/overview',
		needsSave: true
	},
	{
		id: 'edit',
		section: 'tiles',
		group: 'save',
		icon: () => 'tabler:pencil',
		label: () => m.edit(),
		description: () => m.nav_desc_edit(),
		needsSave: true,
		href: '/edit'
	},
	{
		id: 'registry',
		section: 'tiles',
		group: 'save',
		icon: () => 'tabler:stack-2',
		label: () => m.entity_registry(),
		description: () => m.nav_desc_registry(),
		needsSave: true,
		href: '/registry'
	},
	{
		id: 'gps',
		section: 'tiles',
		group: 'save',
		icon: () => 'tabler:world',
		label: () => m.gps(),
		description: () => m.nav_desc_gps(),
		needsSave: true,
		href: '/gps',
		visible: (ctx) => ctx.appState.hasGpsAvailable
	},
	{
		id: 'debug',
		section: 'tiles',
		group: 'save',
		icon: () => 'tabler:bug',
		label: () => m.debug(),
		description: () => m.nav_desc_debug(),
		needsSave: true,
		href: '/debug',
		visible: (ctx) => Boolean(ctx.appState.settings.debug_mode)
	},
	{
		id: 'blueprints',
		section: 'tiles',
		group: 'tools',
		icon: () => 'tabler:blocks',
		label: () => 'Blueprints',
		description: () => m.nav_desc_blueprints(),
		href: '/blueprints'
	},
	{
		id: 'ups',
		section: 'tiles',
		group: 'tools',
		icon: () => 'tabler:database',
		label: () => m.ups(),
		description: () => m.nav_desc_ups(),
		href: '/ups'
	},
	{
		id: 'editor',
		section: 'tiles',
		group: 'tools',
		icon: () => 'tabler:notebook',
		label: () => m.editor(),
		description: () => m.nav_desc_editor(),
		href: '/editor',
		visible: () => !layout.phone
	},
	{
		id: 'tools',
		section: 'tiles',
		group: 'tools',
		icon: () => 'tabler:transform-filled',
		label: () => m.save_migration(),
		description: () => m.nav_desc_tools(),
		href: '/tools',
		visible: () => !layout.phone
	},
	{
		id: 'plugins',
		section: 'tiles',
		group: 'tools',
		icon: () => 'tabler:puzzle',
		label: () => 'Plugins',
		description: () => m.nav_desc_plugins(),
		href: '/plugins'
	},
	{
		id: 'servers',
		section: 'tiles',
		group: 'host',
		icon: () => 'tabler:server',
		label: () => 'Servers',
		description: () => m.nav_desc_servers(),
		href: '/servers',
		visible: () => !isWebBuild || getRemoteMode().active
	},
	{
		id: 'mods',
		section: 'tiles',
		group: 'host',
		icon: () => 'tabler:packages',
		label: () => m.mods_nav(),
		description: () => m.nav_desc_mods(),
		href: '/mods',
		visible: () => !isWebBuild || getRemoteMode().active
	},
	{
		id: 'live',
		section: 'tiles',
		group: 'host',
		icon: () => 'tabler:activity',
		label: () => m.live_nav(),
		description: () => m.nav_desc_live(),
		href: '/live'
	},
	{
		id: 'signal',
		section: 'tiles',
		group: 'host',
		icon: () => 'tabler:broadcast',
		label: () => m.signal(),
		description: () => m.nav_desc_signal(),
		href: '/signal',
		visible: () => !isWebBuild || getRemoteMode().active,
		badge: () => {
			if (!isWebBuild) return getSignalState().armed ? 'armed' : null;
			if (!browser || !getWebSignalSession().connected) return null;
			return getRemoteMode().active ? 'remote' : 'connected';
		}
	},
	{
		id: 'docs',
		section: 'tiles',
		group: 'help',
		icon: () => 'tabler:file-text',
		label: () => m.docs(),
		description: () => m.nav_desc_docs(),
		href: '/docs'
	},
	{
		id: 'wiki',
		section: 'tiles',
		group: 'help',
		icon: () => 'tabler:book',
		label: () => m.docs_wiki(),
		description: () => m.nav_desc_wiki(),
		href: '/wiki'
	},
	{
		id: 'about',
		section: 'tiles',
		group: 'help',
		icon: () => 'tabler:info-circle',
		label: () => m.about(),
		description: () => m.nav_desc_about(),
		href: '/about'
	},
	{
		id: 'open-folder',
		section: 'footer',
		icon: () => 'tabler:folder',
		label: () => m.open_folder(),
		action: 'open-folder',
		visible: (ctx) => ctx.desktop
	},
	{
		id: 'settings',
		section: 'footer',
		icon: () => 'tabler:settings',
		label: () => m.settings(),
		action: 'settings'
	}
];

// Longest `href` match wins on a route-segment boundary, so `/editor` beats `/edit`.
export function activeNavId(pathname: string, ctx: NavContext): string {
	let bestId = '';
	let bestLen = 0;
	for (const item of navItems) {
		if (!item.href) continue;
		const href = typeof item.href === 'string' ? item.href : item.href(ctx);
		if (pathname === href || pathname.startsWith(`${href}/`)) {
			if (href.length > bestLen) {
				bestId = item.id;
				bestLen = href.length;
			}
		}
	}
	return bestId;
}

// The single source of truth for the sidebar → title bar relocation: the sidebar
// excludes exactly this set when `ctx.titleBar`, and the title bar renders it.
export const TITLE_BAR_ACTION_IDS = ['save', 'eject', 'open-folder', 'settings'] as const;

export function isTitleBarAction(id: string): boolean {
	return (TITLE_BAR_ACTION_IDS as readonly string[]).includes(id);
}
