import { describe, expect, test } from 'bun:test';
import { codeLanguage, languageLabel, parseWrapPreference } from '../../src/lib/codeBlocks';

describe('codeLanguage', () => {
  test('reads the fence language from the code element class', () => {
    expect(codeLanguage('hljs language-python')).toBe('python');
    expect(codeLanguage('language-ts')).toBe('ts');
    expect(codeLanguage('language-c++')).toBe('c++');
  });

  test('no language class means no language', () => {
    expect(codeLanguage(undefined)).toBeNull();
    expect(codeLanguage('')).toBeNull();
    expect(codeLanguage('hljs')).toBeNull();
  });
});

describe('languageLabel', () => {
  test('common tags and aliases get readable names', () => {
    expect(languageLabel('python')).toBe('Python');
    expect(languageLabel('py')).toBe('Python');
    expect(languageLabel('ts')).toBe('TypeScript');
    expect(languageLabel('tsx')).toBe('TypeScript');
    expect(languageLabel('js')).toBe('JavaScript');
    expect(languageLabel('cpp')).toBe('C++');
    expect(languageLabel('csharp')).toBe('C#');
    expect(languageLabel('sh')).toBe('Shell');
    expect(languageLabel('SQL')).toBe('SQL');
  });

  test('unknown tags are shown as written', () => {
    expect(languageLabel('zig')).toBe('zig');
  });
});

describe('parseWrapPreference', () => {
  test('only a saved "true" turns wrapping on', () => {
    expect(parseWrapPreference('true')).toBe(true);
    expect(parseWrapPreference('false')).toBe(false);
    expect(parseWrapPreference(null)).toBe(false);
    expect(parseWrapPreference('yes')).toBe(false);
  });
});
