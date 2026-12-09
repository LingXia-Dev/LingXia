import { process } from '@kit.ArkTS';
import { NativeExtensionModule, NativeExtensionReply } from 'lingxia';

interface EchoMessage {
  text: string;
}

/**
 * The echo extension's HarmonyOS side. Register it before the first lxapp opens:
 * `NativeExtensions.register(new EchoModule())` ahead of `Lingxia.quickStart`.
 */
export class EchoModule implements NativeExtensionModule {
  readonly id: string = 'com.example.echo';
  private kept: NativeExtensionReply[] = [];

  call(method: string, payload: string, reply: NativeExtensionReply): void {
    const text = (JSON.parse(payload) as EchoMessage).text;
    // The UI thread's id is the process id.
    const ui = process.tid === process.pid;
    if (text === '') {
      reply.reject('EMPTY', 'nothing to shout');
    } else if (text === 'throw') {
      throw new Error('module failed');
    } else if (text === 'bad') {
      reply.resolve('not json');
    } else if (text === 'drop') {
      return;
    } else if (text === 'never') {
      this.kept.push(reply);
      // The Rust side gave up: forget the reply, as a screen would dismiss itself.
      reply.onCancel(() => {
        this.kept = this.kept.filter((kept: NativeExtensionReply) => kept !== reply);
      });
    } else if (text === 'later') {
      setTimeout(() => reply.resolve(JSON.stringify({ text: `LATER ui=${ui}` } as EchoMessage)), 10);
    } else {
      const answer: EchoMessage = { text: `${text.toUpperCase()} method=${method} ui=${ui}` };
      reply.resolve(JSON.stringify(answer));
    }
  }
}
