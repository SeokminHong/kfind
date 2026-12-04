import { createVar, style } from '@vanilla-extract/css';

import { vars } from '../../theme.css';
import * as frame from '../figure.css';

const controlEdge = createVar();
const focusRing = style({
  selectors: {
    '&:focus-visible': { outlineColor: frame.accent },
  },
});

export const figure = style({
  vars: { [controlEdge]: vars.color.subtle },
  display: 'grid',
  gap: vars.space.medium,
  '@media': {
    '(prefers-color-scheme: dark)': {
      vars: { [controlEdge]: frame.edge },
    },
  },
});

export const controls = style({
  display: 'flex',
  flexWrap: 'wrap',
  alignItems: 'end',
  gap: vars.space.medium,
});

export const field = style({
  display: 'flex',
  flexDirection: 'column',
  gap: vars.space.xsmall,
  minWidth: 0,
  color: frame.muted,
  fontSize: '0.875rem',
  fontWeight: 600,
});

export const select = style([
  focusRing,
  {
    minHeight: '2.75rem',
    maxWidth: '100%',
    paddingInline: vars.space.small,
    border: `1px solid ${controlEdge}`,
    borderRadius: vars.radius.small,
    color: frame.ink,
    background: frame.surface,
  },
]);

export const query = style({
  display: 'flex',
  alignItems: 'center',
  minHeight: '2.75rem',
  paddingInline: vars.space.small,
  borderColor: frame.edge,
  color: frame.ink,
  background: frame.panel,
  fontSize: '0.875rem',
});

export const modes = style({
  display: 'flex',
  flexWrap: 'wrap',
  gap: vars.space.xsmall,
});

export const button = style([
  focusRing,
  {
    minHeight: '2.75rem',
    padding: `${vars.space.xsmall} ${vars.space.small}`,
    border: `1px solid ${controlEdge}`,
    borderRadius: vars.radius.small,
    background: frame.surface,
    color: frame.ink,
    fontSize: '0.875rem',
    selectors: {
      '&:hover': { background: frame.panel },
      '&[aria-pressed="true"]': {
        borderColor: frame.accent,
        color: frame.accent,
        background: frame.panel,
        boxShadow: `inset 0 -2px ${frame.accent}`,
      },
    },
  },
]);

const stageGap = createVar();

export const stages = style({
  vars: { [stageGap]: vars.space.medium },
  display: 'grid',
  gridTemplateColumns: 'repeat(4, minmax(0, 1fr))',
  gap: stageGap,
  '@media': {
    '(max-width: 28rem)': {
      vars: { [stageGap]: vars.space.xsmall },
    },
  },
});

export const stage = style([
  button,
  {
    position: 'relative',
    minWidth: 0,
    paddingInline: vars.space.xsmall,
    fontWeight: 600,
    '@media': {
      '(max-width: 28rem)': {
        paddingInline: 0,
        whiteSpace: 'nowrap',
      },
    },
    selectors: {
      '&:not(:last-child)::after': {
        position: 'absolute',
        insetInlineStart: '100%',
        top: '50%',
        width: stageGap,
        borderBlockStart: `1px solid ${frame.edge}`,
        content: '',
      },
    },
  },
]);

export const detail = style({
  display: 'grid',
  gap: vars.space.small,
  padding: vars.space.medium,
  border: `1px solid ${frame.edge}`,
  borderRadius: vars.radius.small,
  background: frame.panel,
});

export const annotation = style({
  color: frame.muted,
  fontSize: '0.875rem',
});

export const source = style({
  padding: vars.space.medium,
  borderInlineStart: `3px solid ${frame.edge}`,
  color: frame.ink,
  background: frame.surface,
  whiteSpace: 'pre-wrap',
  fontSize: '1.05rem',
  lineHeight: 1.85,
});

export const highlight = style({
  color: frame.surface,
  background: frame.accent,
  borderRadius: vars.radius.small,
  boxDecorationBreak: 'clone',
});

export const context = style({
  color: frame.ink,
  background: frame.panel,
  textDecoration: 'underline',
  textDecorationColor: frame.accent,
  textUnderlineOffset: '0.2em',
});

export const items = style({
  display: 'flex',
  flexWrap: 'wrap',
  gap: vars.space.xsmall,
});

export const code = style({
  color: frame.ink,
  background: frame.surface,
  borderColor: frame.edge,
  selectors: {
    [`&${highlight}`]: {
      color: frame.surface,
      background: frame.accent,
      borderColor: frame.accent,
    },
    [`&${context}`]: { background: frame.panel },
  },
});

export const evidence = style({
  display: 'grid',
  gap: vars.space.small,
  paddingBlockStart: vars.space.small,
  borderBlockStart: `1px solid ${frame.edge}`,
  fontSize: '0.875rem',
});

export const origin = style({
  marginBlockStart: vars.space.xsmall,
  color: frame.muted,
});

export const generation = style({
  display: 'grid',
  gap: vars.space.small,
  fontSize: '0.875rem',
});

export const branches = style({
  margin: 0,
});

export const branch = style({
  display: 'grid',
  gridTemplateColumns: 'minmax(10rem, auto) 1fr',
  alignItems: 'start',
  gap: vars.space.small,
  paddingBlock: vars.space.small,
  borderBlockStart: `1px solid ${frame.edge}`,
  '@media': {
    '(max-width: 36rem)': {
      gridTemplateColumns: '1fr',
      gap: vars.space.xsmall,
    },
  },
});

export const branchDescription = style({
  margin: 0,
  color: frame.muted,
});

export const summary = style([focusRing, { cursor: 'pointer' }]);
