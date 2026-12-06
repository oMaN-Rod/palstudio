import { browser } from '$app/environment';
import { getStoredSessionId } from '$lib/utils/sessionPersistence';

// True from page load until a stored session's reattach is answered (the save
// comes back, or the server no longer has it). Save-only pages show a
// "restoring" spinner meanwhile instead of the "open a save" gate, so a
// refresh never flashes the picker before the save reappears. A timeout keeps
// a backend that never answers from leaving the spinner up for good.
const RESTORE_TIMEOUT_MS = 15_000;

class SessionRestore {
	pending = $state(browser && !!getStoredSessionId());
	#timer: ReturnType<typeof setTimeout> | null = null;

	constructor() {
		if (this.pending) this.#arm();
	}

	start(): void {
		this.pending = true;
		this.#arm();
	}

	done(): void {
		this.pending = false;
		if (this.#timer) clearTimeout(this.#timer);
		this.#timer = null;
	}

	#arm(): void {
		if (this.#timer) clearTimeout(this.#timer);
		this.#timer = setTimeout(() => this.done(), RESTORE_TIMEOUT_MS);
	}
}

export const sessionRestore = new SessionRestore();
