import React from 'react';
import '../../tailwind.css';
import type { PageConfig } from '@lingxia/webview';

export const config = { title: 'About' } satisfies PageConfig;

export default function AboutPage() {
  return (
    <div className="min-h-screen bg-canvas px-5 py-6">
      <div className="rounded-2xl bg-surface shadow-sm p-5">
        <p className="text-base font-semibold text-text">LingXia Showcase (WebView)</p>
        <p className="text-sm text-muted mt-2">
          A pushed page on top of the chat page. Back returns to the chat.
        </p>
      </div>
    </div>
  );
}
