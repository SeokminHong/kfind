import { style } from '@vanilla-extract/css';

import { vars } from '../../theme.css';
import { accent, edge, ink, muted, panel, secondary } from '../figure.css';

export const rows = style({
  display: 'grid',
  gap: vars.space.xsmall,
  margin: 0,
});

export const row = style({
  display: 'grid',
  gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 11rem), 1fr))',
  gap: vars.space.small,
  alignItems: 'baseline',
  padding: vars.space.small,
  background: panel,
  borderInlineStart: `3px solid ${accent}`,
  fontSize: '0.875rem',
});

export const detail = style({
  margin: 0,
  color: muted,
});

export const sequence = style({
  display: 'grid',
  gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 9rem), 1fr))',
  gap: vars.space.small,
  padding: 0,
  margin: 0,
  listStyle: 'none',
});

export const step = style({
  padding: vars.space.small,
  background: panel,
  borderBlockStart: `3px solid ${accent}`,
  fontSize: '0.875rem',
});

export const rail = style({ stroke: edge, fill: 'none' });
export const path = style({ stroke: accent, strokeWidth: 2, fill: 'none' });
export const alternative = style({
  stroke: secondary,
  strokeWidth: 2,
  strokeDasharray: '4 3',
  fill: 'none',
});
export const point = style({ fill: accent });
export const arrow = style({ fill: accent });
export const label = style({ fill: ink, fontSize: '15px' });
export const offset = style({ fill: muted, fontSize: '13px' });
