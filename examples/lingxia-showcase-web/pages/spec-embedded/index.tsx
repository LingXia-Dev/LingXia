import React from 'react';
import '../../tailwind.css';
import type { PageConfig } from '@lingxia/webview';

export const config = { title: { message: 'title.specEmbedded' } } satisfies PageConfig;

export default function SpecEmbeddedPage() {
  return (
    <div data-testid="spec-embedded-page" className="p-4 text-sm">
      Host page of the embedded-document specs. Nothing to do here by hand.
    </div>
  );
}
