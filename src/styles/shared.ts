import { css } from "lit";

/**
 * Shared CSS reset injected into every Lit Shadow Root so `box-sizing: border-box`,
 * zeroed user-agent margins/paddings, `user-select: none`, and cursor auto-hiding
 * work identically to `docs/prototype/index.html` across Shadow DOM boundaries.
 */
export const shadowResetStyles = css`
  *,
  *::before,
  *::after {
    box-sizing: border-box;
    margin: 0;
    padding: 0;
    user-select: none;
    -webkit-user-select: none;
  }

  :host {
    cursor: var(--app-cursor, default);
  }
`;
