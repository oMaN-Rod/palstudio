import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';

import Guide from '../+page.md';

describe('server setup guide', () => {
	const body = render(Guide).body;

	it('lists hosting options without the partner referral', () => {
		expect(body).toContain('id="hosting-options"');
		expect(body).not.toMatch(/centrix/i);
	});

	it('points readers behind CGNAT to hosting options', () => {
		expect(body).toContain('href="#hosting-options"');
	});
});
