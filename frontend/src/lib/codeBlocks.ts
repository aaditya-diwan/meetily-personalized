/** Code blocks in the copilot's replies (Meeting Copilot Phase 6b). Pure, tested. */

/** The language of a fenced block, from the `language-…` class on its `<code>`. */
export function codeLanguage(className: string | undefined): string | null {
  const match = (className ?? '').split(/\s+/).find(name => name.startsWith('language-'));
  const language = match?.slice('language-'.length);
  return language ? language : null;
}

const LABELS: Record<string, string> = {
  bash: 'Shell',
  c: 'C',
  'c++': 'C++',
  cpp: 'C++',
  cs: 'C#',
  csharp: 'C#',
  css: 'CSS',
  go: 'Go',
  html: 'HTML',
  java: 'Java',
  javascript: 'JavaScript',
  js: 'JavaScript',
  json: 'JSON',
  jsx: 'JavaScript',
  kotlin: 'Kotlin',
  kt: 'Kotlin',
  md: 'Markdown',
  markdown: 'Markdown',
  php: 'PHP',
  powershell: 'PowerShell',
  ps1: 'PowerShell',
  py: 'Python',
  python: 'Python',
  rb: 'Ruby',
  ruby: 'Ruby',
  rs: 'Rust',
  rust: 'Rust',
  scala: 'Scala',
  sh: 'Shell',
  shell: 'Shell',
  sql: 'SQL',
  swift: 'Swift',
  ts: 'TypeScript',
  tsx: 'TypeScript',
  typescript: 'TypeScript',
  xml: 'XML',
  yaml: 'YAML',
  yml: 'YAML',
};

/** A readable name for a fence's language tag; unknown tags are shown as written. */
export function languageLabel(language: string): string {
  return LABELS[language.toLowerCase()] ?? language;
}

/** localStorage key for the "wrap long code lines" preference. */
export const WRAP_CODE_KEY = 'copilotWrapCode';

/** The saved wrap preference. Anything but "true" (including nothing saved) means scroll. */
export function parseWrapPreference(saved: string | null): boolean {
  return saved === 'true';
}
