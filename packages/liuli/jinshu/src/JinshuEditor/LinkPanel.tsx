/** The link panel's form: the words, the address and the document's own sections. */
import { cx, useId, useLocal, type ElementHandle } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { pasteWords } from '../internal/textTools';
import { jinshuText } from '../i18n/text';
import { linkAddress, type LinkTarget } from './inlineMarkdown';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';

export interface LinkPanelProps {
  /** What the panel opened on; its label and address fill the fields. */
  readonly target: LinkTarget;
  /** The two fields, for the focus: the words, and the address. */
  readonly textField: ElementHandle;
  readonly addressField: ElementHandle;
  /** The headings a link can point to. */
  readonly sections: readonly { readonly id: string; readonly label: string }[];
  readonly allowedLxApps?: readonly string[];
  /** Whether the document has a block an in-page `#id` can go to. */
  readonly hasTarget: (id: string) => boolean;
  readonly onApply: (href: string, label: string) => void;
  /** What is typed so far: the link it makes, or its words as they are while the address is none. */
  readonly onTyped: (form: { readonly href?: string; readonly words: string; readonly pending: string }) => void;
  readonly onRemove: () => void;
}

export function LinkPanel({ target, textField, addressField, sections, allowedLxApps, hasTarget, onApply, onTyped, onRemove }: LinkPanelProps) {
  const errorId = useId();
  const label = useLocal(target.label);
  const address = useLocal(target.href ?? '');
  // The address that was refused; typing on clears the reason.
  const refused = useLocal<string | null>(null);
  const checked = linkAddress(address.value, { allowedLxApps, hasTarget });
  const empty = address.value.trim() === '';
  const problem = refused.value !== address.value ? null : empty ? { problem: 'missing' as const } : 'problem' in checked ? checked : null;
  const apply = () => {
    if (empty || 'problem' in checked) {
      refused.set(address.value);
      addressField.focus();
    }
    else onApply(checked.href, label.value.trim());
  };
  const typed = (next: { readonly label?: string; readonly address?: string }) => {
    const [words, to] = [next.label ?? label.value, next.address ?? address.value];
    if (words !== label.value) label.set(words);
    if (to !== address.value) address.set(to);
    const link = linkAddress(to, { allowedLxApps, hasTarget });
    const pending = [words !== target.label ? words : '', to !== target.href ? to : ''].filter(Boolean).join(' ');
    onTyped('href' in link ? { href: link.href, words: words.trim(), pending } : { words: pending, pending });
  };
  const keys = {
    Enter: (event: { preventDefault(): void }) => {
      event.preventDefault();
      apply();
    },
  };
  return (
    <view className={e.link.base}>
      <input
        ref={textField}
        aria-label={jinshuText('@jinshu.editor.link.text')}
        bind={label}
        placeholder={jinshuText('@jinshu.editor.link.textPlaceholder')}
        onChange={text => typed({ label: text })}
        onPaste={event => pasteWords(event, label.value, text => typed({ label: text }))}
        keys={keys}
        className={e.link.text}
      />
      <input
        ref={addressField}
        aria-label={jinshuText('@jinshu.editor.link.address')}
        aria-invalid={problem !== null}
        aria-describedby={problem ? errorId : undefined}
        bind={address}
        placeholder={jinshuText('@jinshu.editor.link.addressPlaceholder')}
        autoCapitalize="none"
        enterKeyHint="done"
        onChange={text => typed({ address: text })}
        onPaste={event => pasteWords(event, address.value, text => typed({ address: text }))}
        keys={keys}
        className={e.link.href}
      />
      {problem && (
        <text id={errorId} role="alert" className={e.link.problem}>
          {problem.problem === 'scheme'
            ? jinshuText('@jinshu.editor.link.problem.scheme', { scheme: problem.scheme })
            : jinshuText(`@jinshu.editor.link.problem.${problem.problem}`)}
        </text>
      )}
      {sections.length > 0 && (
        <view className={e.link.sections}>
          <text className={e.link.sectionsTitle}>{jinshuText('@jinshu.editor.link.sections')}</text>
          <view className={e.link.sectionList}>
            {sections.map(section => (
              <button
                key={section.id}
                aria-current={address.value === `#${section.id}` ? 'location' : undefined}
                onClick={() => typed({ ...(label.value ? {} : { label: section.label }), address: `#${section.id}` })}
                className={cx(e.link.section, address.value === `#${section.id}` && e.link.sectionSelected)}
              >
                <text className={e.link.sectionText}>{section.label}</text>
              </button>
            ))}
          </view>
        </view>
      )}
      <view className={e.link.actions}>
        {target.href !== undefined && (
          <Button label={jinshuText('@jinshu.editor.link.remove')} size="sm" variant="ghost" onClick={onRemove} />
        )}
        <Button
          label={jinshuText(target.href === undefined ? '@jinshu.editor.insert' : '@jinshu.editor.link.update')}
          size="sm"
          variant="primary"
          disabled={empty}
          onClick={apply}
        />
      </view>
    </view>
  );
}
