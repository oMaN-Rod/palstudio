import * as m from '$i18n/messages';
import type { ImageQuality, QualityTier } from './mapQuality';

export function qualityLabel(tier: QualityTier): string {
	switch (tier) {
		case 'potato':
			return m.map_quality_potato();
		case 'low':
			return m.map_quality_low();
		case 'medium':
			return m.map_quality_medium();
		case 'high':
			return m.map_quality_high();
		case 'max':
			return m.map_quality_max();
		case 'epic':
			return m.map_quality_epic();
	}
}

export function qualityDescription(tier: QualityTier): string {
	switch (tier) {
		case 'potato':
			return m.map_quality_potato_desc();
		case 'low':
			return m.map_quality_low_desc();
		case 'medium':
			return m.map_quality_medium_desc();
		case 'high':
			return m.map_quality_high_desc();
		case 'max':
			return m.map_quality_max_desc();
		case 'epic':
			return m.map_quality_epic_desc();
	}
}

export function imageQualityLabel(image: ImageQuality): string {
	switch (image) {
		case 'low':
			return m.map_quality_low();
		case 'medium':
			return m.map_quality_medium();
		case 'high':
			return m.map_quality_high();
	}
}

export function imageQualityDescription(image: ImageQuality): string {
	switch (image) {
		case 'low':
			return m.map_image_quality_low_desc();
		case 'medium':
			return m.map_image_quality_medium_desc();
		case 'high':
			return m.map_image_quality_high_desc();
	}
}
