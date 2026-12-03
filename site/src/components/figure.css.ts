import { createVar, style } from '@vanilla-extract/css';

import { vars } from '../theme.css';

export const ink = createVar();
export const muted = createVar();
export const accent = createVar();
export const secondary = createVar();
export const edge = createVar();
export const surface = createVar();
export const panel = createVar();

export const figure = style({
  vars: {
    [ink]: vars.color.heading,
    [muted]: vars.color.muted,
    [accent]: vars.color.link,
    [secondary]: vars.color.success,
    [edge]: vars.color.borderStrong,
    [surface]: vars.color.surface,
    [panel]: vars.color.surfaceMuted,
  },
  margin: `${vars.space.large} 0 ${vars.space.xlarge}`,
  padding: vars.space.medium,
  minWidth: 0,
  color: ink,
  background: surface,
  border: `1px solid ${edge}`,
  borderRadius: vars.radius.small,
  overflowWrap: 'anywhere',
  '@media': {
    '(prefers-color-scheme: dark)': {
      vars: {
        [ink]: '#edf2f7',
        [muted]: '#bec9d8',
        [accent]: '#91c3ff',
        [secondary]: '#84dfb0',
        [edge]: '#68788b',
        [surface]: '#161e2a',
        [panel]: '#222d3c',
      },
      colorScheme: 'dark',
    },
  },
});

export const caption = style({
  marginBlockStart: vars.space.medium,
  color: muted,
  fontSize: '0.875rem',
});

export const chart = style({
  display: 'block',
  width: '100%',
  maxWidth: '25rem',
  height: 'auto',
  marginInline: 'auto',
});

export const chartImage = style({
  display: 'block',
  width: '100%',
  height: 'auto',
});
