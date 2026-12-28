/** Blocks and inlines of an app as they are stored, whatever made them. */
export const ownBlock = (type, attributes, fallback, { id, version = 1, ...content }) => ({ id, type, version, attributes, fallback, ...content });
export const ownInline = (type, attributes, fallback, { id, version = 1 }) => ({ id, inline: type, version, attributes, fallback });
