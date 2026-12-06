import { getLiveActors } from '$lib/data/liveActors.svelte';
import type { LiveFrameJson } from '$lib/signal/session.svelte';
import { MessageType } from '$types';
import type { WSMessageHandler } from '../types';

export const liveFrameHandler: WSMessageHandler = {
	type: MessageType.LIVE_FRAME,
	async handle(data: LiveFrameJson) {
		getLiveActors().applyFrame(data);
	}
};

// The server acknowledges a live subscription with `{ active: true }`; the
// frames that follow are what matter, so the ack only needs a home (without
// one the dispatcher warned "No handler registered" on every map visit).
export const subscribeLiveHandler: WSMessageHandler = {
	type: MessageType.SUBSCRIBE_LIVE,
	async handle() {}
};

export const liveHandlers = [liveFrameHandler, subscribeLiveHandler];
