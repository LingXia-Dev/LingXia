// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Confirm, Parts, Alert, LongAnswer, Ask, Form, Filters, Navigation, History, MoveTo, Comments, Detents, Beside, TallForm, Required, Full, Hero } from '../../core/src/Dialog/Dialog.examples';
import { t } from '@lingxia/view';
import { Lead, PageSection, Stage } from '../components/Layout';
import { doc } from '../components/docText';

export function Content() {
  return (
    <>
      <Lead text={doc("Dialog.lead", "Use a dialog for a decision or a short task that must be finished before going on: centered, beside the page, or at the bottom in reach of a thumb.")}>
        <Confirm />
      </Lead>
      <PageSection title={t('section.parts')}>
        <Stage caption={doc("Dialog.examples.Parts", "Title, then the body, then the actions with the main one last")} bare>
          <Parts />
        </Stage>
      </PageSection>
      <PageSection title={t('section.variants')}>
        <Stage caption={doc("Dialog.examples.Alert", "AlertDialog runs the action: loading, then a failure to retry")}>
          <Alert />
        </Stage>
        <Stage caption={doc("Dialog.examples.LongAnswer", "A long answer: on a phone the actions stack, the main one on top")}>
          <LongAnswer />
        </Stage>
        <Stage caption={doc("Dialog.examples.Ask", "A one-line confirm from a handler, answered true or false")}>
          <Ask />
        </Stage>
        <Stage caption={doc("Dialog.examples.Form", "A short task: renaming")}>
          <Form />
        </Stage>
        <Stage caption={doc("Dialog.examples.Filters", "At the end edge, beside the list it filters")}>
          <Filters />
        </Stage>
        <Stage caption={doc("Dialog.examples.Navigation", "At the start edge, narrow, for an app's places")}>
          <Navigation />
        </Stage>
        <Stage caption={doc("Dialog.examples.History", "Its body handed to a List that pages in from its end")}>
          <History />
        </Stage>
        <Stage caption={doc("Dialog.examples.MoveTo", "At the bottom, in reach of a thumb")}>
          <MoveTo />
        </Stage>
        <Stage caption={doc("Dialog.examples.Comments", "Expandable: opens halfway, drags up")}>
          <Comments />
        </Stage>
        <Stage caption={doc("Dialog.examples.Detents", "Its own detents: a quarter, half and most of the screen")}>
          <Detents />
        </Stage>
        <Stage caption={doc("Dialog.examples.Beside", "Non-modal: no scrim, the page stays in use")}>
          <Beside />
        </Stage>
        <Stage caption={doc("Dialog.examples.TallForm", "A form taller than the sheet, its actions kept in view")}>
          <TallForm />
        </Stage>
        <Stage caption={doc("Dialog.examples.Required", "A question that must be answered")}>
          <Required />
        </Stage>
        <Stage caption={doc("Dialog.examples.Full", "Full screen, for a task with its own content")}>
          <Full />
        </Stage>
        <Stage caption={doc("Dialog.examples.Hero", "A picture above the title, for a dialog that introduces something")}>
          <Hero />
        </Stage>
      </PageSection>
    </>
  );
}
