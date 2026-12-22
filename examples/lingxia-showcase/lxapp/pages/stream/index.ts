import type { ChartData } from "../../shared/stream-types";
import { definePage } from '@lingxia/logic';

interface Message {
  id: string;
  role: 'user' | 'assistant';
  content: string;
  chart?: ChartData;
}

type ChatChunk =
  | { type: 'token'; token: string }
  | { type: 'artifact'; chart: ChartData };

interface MockScenario {
  text: string;
  chart?: ChartData;
}

const SCENARIOS: MockScenario[] = [
  {
    text:
      'A Logic action written as an async generator is a stream. Each yield ' +
      'reaches the View\u2019s onData as it happens \u2014 a chunk, not a copy of the page data. ' +
      'The View calls cancel() to return the generator, ' +
      'which runs its finally block for cleanup.',
  },
  {
    text:
      'useAction runs a streaming action and hands each chunk to onData, in the order it was yielded. ' +
      'pending stays true until the generator returns; ' +
      'a thrown error ends the stream and becomes the action\u2019s error.',
  },
  {
    text: "Here's the revenue breakdown for H1 2024:",
    chart: {
      kind: 'bar',
      title: 'Monthly Revenue (\u00A5K)',
      series: [
        { label: 'Jan', value: 42 },
        { label: 'Feb', value: 58 },
        { label: 'Mar', value: 39 },
        { label: 'Apr', value: 67 },
        { label: 'May', value: 72 },
        { label: 'Jun', value: 54 },
      ],
    },
  },
  {
    text: 'Orders by sales channel this quarter:',
    chart: {
      kind: 'bar',
      title: 'Orders',
      series: [
        { label: 'App',    value: 4800 },
        { label: 'Web',    value: 3200 },
        { label: 'Stores', value: 2900 },
      ],
    },
  },
  {
    text: 'User growth has been accelerating each quarter:',
    chart: {
      kind: 'line',
      title: 'DAU Growth (thousands)',
      series: [
        { label: 'Q1 \'24', value: 12 },
        { label: 'Q2 \'24', value: 28 },
        { label: 'Q3 \'24', value: 41 },
        { label: 'Q4 \'24', value: 69 },
        { label: 'Q1 \'25', value: 95 },
      ],
    },
  },
  {
    text: 'Support response time over the past 6 months (p95, hours):',
    chart: {
      kind: 'line',
      title: 'p95 Response time (h)',
      series: [
        { label: 'Nov', value: 18 },
        { label: 'Dec', value: 22 },
        { label: 'Jan', value: 15 },
        { label: 'Feb', value: 12 },
        { label: 'Mar', value: 10 },
        { label: 'Apr', value: 9  },
      ],
    },
  },
  {
    text: 'Traffic is distributed across these sources:',
    chart: {
      kind: 'pie',
      title: 'Traffic Sources',
      series: [
        { label: 'Organic',  value: 38 },
        { label: 'Referral', value: 27 },
        { label: 'Social',   value: 21 },
        { label: 'Direct',   value: 14 },
      ],
    },
  },
  {
    text: 'Platform distribution of active users:',
    chart: {
      kind: 'pie',
      title: 'Platform Share',
      series: [
        { label: 'iOS',       value: 41 },
        { label: 'Android',   value: 35 },
        { label: 'HarmonyOS', value: 16 },
        { label: 'macOS',     value: 8  },
      ],
    },
  },
];

async function* mockChatStream(kind?: string): AsyncGenerator<ChatChunk, void> {
  const choices = ['bar', 'line', 'pie'].includes(kind || '') ? SCENARIOS.filter(item => item.chart?.kind === kind) : SCENARIOS;
  const scenario = choices[Math.floor(Math.random() * choices.length)];

  await new Promise<void>((r) => setTimeout(r, 350 + Math.random() * 450));

  for (const word of scenario.text.split(' ')) {
    await new Promise<void>((r) => setTimeout(r, 35 + Math.random() * 55));
    yield { type: 'token', token: word + ' ' };
  }

  if (scenario.chart) {
    await new Promise<void>((r) => setTimeout(r, 180));
    yield { type: 'artifact', chart: scenario.chart };
  }
}

export default definePage({
  data: {
    messages: [] as Message[],
    isStreaming: false,
  },
  setup(page) {
    const actions = {
      async *onSend(params: { text: string; chartKind?: string }): AsyncGenerator<ChatChunk, void> {
        const text = params.text.trim();
        const userMsg: Message = {
          id: `u${Date.now()}`,
          role: 'user',
          content: text,
        };
        page.update(d => {
          d.messages.push(userMsg);
          d.isStreaming = true;
        });

        let accumulated = '';
        let chartData: ChartData | undefined;

        try {
          for await (const chunk of mockChatStream(params.chartKind)) {
            if (chunk.type === 'token') accumulated += chunk.token;
            if (chunk.type === 'artifact') chartData = chunk.chart;
            yield chunk;
          }
        } finally {
          const assistantMsg: Message = {
            id: `a${Date.now()}`,
            role: 'assistant',
            content: accumulated || '(no response)',
            chart: chartData,
          };
          page.update(d => {
            d.messages.push(assistantMsg);
            d.isStreaming = false;
          });
        }
      },
      // Asked the moment the View mounts: answered only once the bridge is up and the View holds
      // Logic's first snapshot, which it echoes.
      onConversation(): { messages: number } {
        return { messages: page.data.messages.length };
      },
      onClear() {
        page.set({ messages: [] });
      },
    };
    return {
      actions,
    };
  },
});
