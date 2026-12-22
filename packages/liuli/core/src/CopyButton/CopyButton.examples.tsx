import { Code } from '../Code/Code';
import { CopyButton, type CopyButtonProps } from './CopyButton';

/** Sharing a list: the link, and a button that copies it with words on it. */
export function InviteLink() {
  const link = 'https://notes.example.com/s/q3-plan';
  return (
    <view className="gap-2">
      <text className="text-footnote text-muted">Anyone with the link can view</text>
      <view className="flex-row items-center gap-3">
        <text className="grow basis-0 min-w-0 truncate text-body text-text select-text">{link}</text>
        <CopyButton text={link} label="Copy link" data-testid="invite" />
      </view>
    </view>
  );
}

/** A value to paste into another app, with an icon button beside it. */
export function Inline() {
  return (
    <view className="flex-row items-center gap-1">
      <text className="text-body text-text select-text"><Code text="LX-7F2C-91QA" /></text>
      <CopyButton text="LX-7F2C-91QA" data-testid="code" />
    </view>
  );
}

/** The home tile. */
export function Specimen() {
  return <CopyButton text="Liuli" label="Copy" />;
}

/** The playground's props that are not plain values. */
export function playground() {
  return { text: 'https://notes.example.com/s/q3-plan' } satisfies Partial<CopyButtonProps>;
}
