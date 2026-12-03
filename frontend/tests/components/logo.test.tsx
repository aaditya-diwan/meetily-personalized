import React from 'react';
import { afterAll, afterEach, expect, mock, test } from 'bun:test';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';

// Load originals before mocking, then load consumers after their UI boundaries are mocked.
const originals = await Promise.all([
  '../../src/components/ui/dialog',
  '../../src/components/About',
  'next/image',
].map(async path => [path, { ...await import(path) }] as const));
afterAll(() => { for (const [path, exports] of originals) mock.module(path, () => exports); });

const Container = ({ children }: { children?: React.ReactNode }) => <div>{children}</div>;
mock.module('../../src/components/ui/dialog', () => ({
  Dialog: Container, DialogContent: Container, DialogTitle: Container, DialogTrigger: Container,
}));
mock.module('../../src/components/About', () => ({ About: () => null }));
mock.module('next/image', () => ({
  default: ({ priority, ...props }: React.ImgHTMLAttributes<HTMLImageElement> & { priority?: boolean }) => <img {...props} />,
}));
const { default: Logo } = await import('../../src/components/Logo');

let renderer: ReactTestRenderer | undefined;
afterEach(async () => {
  if (renderer) await act(async () => renderer!.unmount());
  renderer = undefined;
});

test('collapsed logo uses the bundled pencil', async () => {
  await act(async () => { renderer = create(<Logo isCollapsed />); });
  expect(renderer!.root.findByType('img').props.src).toBe('/logo-collapsed.png');
  expect(JSON.stringify(renderer!.toJSON())).not.toContain('asset://');
});

test('expanded logo keeps its text', async () => {
  await act(async () => { renderer = create(<Logo isCollapsed={false} />); });
  expect(renderer!.root.findAllByType('img')).toHaveLength(0);
  expect(renderer!.root.findByType('button').props['aria-label']).toBe('About Meetily');
  expect(renderer!.root.findByType('button').findByType('span').children).toEqual(['Meetily']);
});
