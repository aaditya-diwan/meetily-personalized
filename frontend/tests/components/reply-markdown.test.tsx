import React from 'react';
import { afterEach, expect, mock, test } from 'bun:test';
import { act, create, type ReactTestInstance, type ReactTestRenderer } from 'react-test-renderer';
import { ReplyMarkdown } from '../../src/components/overlay/ReplyMarkdown';

let renderer: ReactTestRenderer | undefined;
afterEach(async () => {
  if (renderer) await act(async () => renderer!.unmount());
  renderer = undefined;
});

async function render(text: string, wrapCode = false, onToggleWrap: () => void = () => undefined) {
  await act(async () => {
    renderer = create(<ReplyMarkdown text={text} wrapCode={wrapCode} onToggleWrap={onToggleWrap} />);
  });
  return renderer!;
}

const classOf = (node: ReactTestInstance) => String(node.props.className ?? '');
const textOf = (node: ReactTestInstance): string =>
  node.children.map(child => (typeof child === 'string' ? child : textOf(child))).join('');

const PYTHON_REPLY = [
  'Use a hash map to track seen values.',
  '',
  '```python',
  'def two_sum(nums, target):',
  '    return None',
  '```',
  '- O(n) time',
].join('\n');

test('a fenced block is highlighted and labelled with its language', async () => {
  const root = (await render(PYTHON_REPLY)).root;
  const pre = root.findByType('pre');
  const keywords = pre.findAll(node => node.type === 'span' && classOf(node).includes('hljs-keyword'));
  expect(keywords.map(textOf)).toContain('def');
  expect(textOf(pre)).toContain('def two_sum(nums, target):\n    return None');
  expect(root.findAll(node => node.type === 'span' && textOf(node) === 'Python').length).toBeGreaterThan(0);
  // The sentence and bullets around it still render as Markdown.
  expect(textOf(root.findByType('p'))).toBe('Use a hash map to track seen values.');
  expect(textOf(root.findByType('li'))).toBe('O(n) time');
});

test('code scrolls sideways by default and wraps when asked', async () => {
  const scrolling = classOf((await render(PYTHON_REPLY, false)).root.findByType('pre'));
  expect(scrolling).toContain('overflow-x-auto');
  expect(scrolling).toContain('whitespace-pre');
  expect(scrolling).not.toContain('whitespace-pre-wrap');
  await act(async () => renderer!.unmount());

  const wrapping = classOf((await render(PYTHON_REPLY, true)).root.findByType('pre'));
  expect(wrapping).toContain('whitespace-pre-wrap');
  expect(wrapping).not.toContain('overflow-x-auto');
});

test('the wrap button on a code block toggles the preference', async () => {
  const onToggleWrap = mock(() => undefined);
  const root = (await render(PYTHON_REPLY, false, onToggleWrap)).root;
  const button = root.findByType('button');
  expect(button.props['aria-pressed']).toBe(false);
  await act(async () => button.props.onClick());
  expect(onToggleWrap).toHaveBeenCalledTimes(1);
});

test('inline code is not a block', async () => {
  const root = (await render('Call `two_sum` with the list.')).root;
  expect(root.findAllByType('pre')).toHaveLength(0);
  expect(root.findAllByType('button')).toHaveLength(0);
  expect(textOf(root.findByType('code'))).toBe('two_sum');
});

test('an unknown language and a fence still streaming render as plain code', async () => {
  const unknown = (await render('```notalanguage\nsome code\n```')).root;
  expect(textOf(unknown.findByType('pre'))).toContain('some code');
  expect(unknown.findAll(node => node.type === 'span' && textOf(node) === 'notalanguage').length).toBeGreaterThan(0);
  await act(async () => renderer!.unmount());

  const streaming = (await render('Approach.\n\n```js\nconst a = 1')).root;
  expect(textOf(streaming.findByType('pre'))).toContain('const a = 1');
});

test('replies stay inert: no raw HTML, links or remote images', async () => {
  const root = (await render('Hi <b>bold</b> <script>x()</script> [site](https://example.com) ![logo](https://example.com/a.png)')).root;
  expect(root.findAllByType('b')).toHaveLength(0);
  expect(root.findAllByType('script')).toHaveLength(0);
  expect(root.findAllByType('a')).toHaveLength(0);
  expect(root.findAllByType('img')).toHaveLength(0);
  const text = textOf(root);
  expect(text).toContain('site');
  expect(text).toContain('[logo]');
});
