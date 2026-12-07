import '../../theme/index.css';

// For specs only: the module throws while it loads, before any render, as a page whose View chunk
// is missing does. The page still opens and shows the recovery panel.
throw new Error('spec-unloadable: this page fails to load on purpose');

export function render() {
  return <page />;
}
