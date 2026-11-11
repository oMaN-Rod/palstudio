// @vitest-environment jsdom
import '$utils/__tests__/fixtures/animatePolyfill';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';

vi.mock('$lib/utils/websocketUtils', () => ({ send: vi.fn(), sendAndWait: vi.fn() }));

vi.mock('$states', async (importOriginal) => {
	const actual = await importOriginal<typeof import('$states')>();
	const { ServerState } = await import('$lib/states/serverState.svelte');
	const server = new ServerState();
	return { ...actual, getServerState: () => server };
});

import CreateServerModal from '../CreateServerModal.svelte';

const hostedLink = () => document.querySelector('a[href*="centrix"]');
const hostedButton = () => screen.queryByRole('button', { name: 'Hosted' });
const createButton = () => document.querySelector('[data-modal-primary]');

describe('CreateServerModal hosted option', () => {
	it('opens on the Docker form by default', () => {
		render(CreateServerModal, { closeModal: vi.fn() });

		expect(hostedButton()).toBeNull();
		expect(hostedLink()).toBeNull();
		expect(createButton()).not.toBeNull();
	});

	it('does not render the hosting partner', () => {
		render(CreateServerModal, { closeModal: vi.fn() });

		expect(screen.queryByText(/centrix/i)).toBeNull();
	});

	it('falls back to the Docker form when opened as hosted', async () => {
		const closeModal = vi.fn();
		render(CreateServerModal, { closeModal, initialType: 'hosted' });

		expect(hostedButton()).toBeNull();
		expect(hostedLink()).toBeNull();
		expect(screen.getByLabelText('Container Name')).not.toBeNull();

		await fireEvent.input(screen.getByLabelText('Display Name'), { target: { value: 'Test' } });
		await fireEvent.click(createButton()!);

		expect(closeModal).toHaveBeenCalledWith(expect.objectContaining({ server_type: 'docker' }));
	});
});
