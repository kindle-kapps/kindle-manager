import { readFile } from 'node:fs/promises';
import ts from 'typescript';

async function readDictionary(language) {
  const url = new URL(`../src/i18n/${language}.ts`, import.meta.url);
  const source = await readFile(url, 'utf8');
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 },
  });
  const dictionary = await import(`data:text/javascript,${encodeURIComponent(outputText)}`);
  return dictionary[language];
}

const placeholders = text => [...new Set(text.match(/\{\w+\}/g) ?? [])].sort().join(' ');
const languages = ['en', 'es'];
const dictionaries = await Promise.all(languages.map(readDictionary));
const [english] = dictionaries;
const keys = Object.keys(english);

const rust = await readFile(new URL('../src-tauri/src/messages.rs', import.meta.url), 'utf8');
const codeBlock = /^error_codes! \{\r?\n([\s\S]*?)^\}/m.exec(rust)?.[1];
if (!codeBlock) throw new Error('Cannot find the Rust error code registry.');
const codes = codeBlock.trim().split(/\r?\n/).map(line => {
  const code = /^\s*\w+ => "([a-z0-9_]+)",\s*$/.exec(line)?.[1];
  if (!code) throw new Error(`Invalid Rust error code entry ${line}`);
  return code;
});

const problems = [];
for (const [index, language] of languages.entries()) {
  const dictionary = dictionaries[index];
  for (const key of new Set([...keys, ...Object.keys(dictionary)])) {
    if (!Object.hasOwn(dictionary, key)) {
      problems.push(`${language} is missing ${key}`);
    } else if (!Object.hasOwn(english, key)) {
      problems.push(`${language} has an extra key ${key}`);
    } else if (placeholders(dictionary[key]) !== placeholders(english[key])) {
      problems.push(`${language} has different placeholders for ${key}`);
    }
  }
  for (const code of codes) {
    if (!Object.hasOwn(dictionary, `error_${code}`)) {
      problems.push(`${language} is missing a translation for Rust error ${code}`);
    }
  }
}

if (problems.length) {
  console.error(problems.join('\n'));
  process.exitCode = 1;
} else {
  console.log(`Checked ${keys.length} translation keys in ${languages.length} languages and ${codes.length} Rust error codes.`);
}
