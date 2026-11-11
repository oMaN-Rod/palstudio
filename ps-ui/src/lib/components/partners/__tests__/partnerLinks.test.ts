import * as m from '$i18n/messages';
import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';

vi.mock('$states', async (importOriginal) => ({
	...(await importOriginal<typeof import('$states')>()),
	getAppState: () => ({ version: '' })
}));

import Cta from '$components/landing/Cta.svelte';
import { CENTRIX } from '$lib/partners/centrixnodes';
import AboutPage from '../../../../routes/about/+page.svelte';
import PartnerCard from '../PartnerCard.svelte';

const offer = m.landing_partner_offer({ code: CENTRIX.code, discount: CENTRIX.discount });

describe('About partner card', () => {
	const body = render(PartnerCard).body;

	it('links to the referral page with the offer and disclosure', () => {
		expect(body).toContain(`href="${CENTRIX.url}"`);
		expect(body).toContain(m.about_partners_heading());
		expect(body).toContain(
			m.about_partner_offer({ code: CENTRIX.code, discount: CENTRIX.discount })
		);
		expect(body).toContain(m.about_partner_disclosure());
	});
});

describe('landing footer partner line', () => {
	const body = render(Cta).body;

	it('does not render the partner offer', () => {
		expect(body).not.toMatch(/centrix/i);
		expect(body).not.toContain(m.landing_partner_label());
		expect(body).not.toContain(offer);
		expect(body).not.toContain(m.about_partner_disclosure());
	});

	it('still renders the community links', () => {
		expect(body).toContain('aria-label="Discord"');
	});
});

describe('About page', () => {
	const body = render(AboutPage).body;

	it('does not render the partner card', () => {
		expect(body).not.toMatch(/centrix/i);
		expect(body).not.toContain(m.about_partners_heading());
		expect(body).not.toContain(m.about_partner_disclosure());
	});

	it('still renders the other cards', () => {
		expect(body).toContain('card-tilt');
	});
});
