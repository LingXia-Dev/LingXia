import { jsx, jsxs, Fragment } from './jsx-runtime.js';

export { Fragment };

export const jsxDEV = (type, props, key, isStatic) => (isStatic ? jsxs : jsx)(type, props, key);
