import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { catalog } from '../../../scripts/texts.mjs';
import { navigation } from '../../components/layout/navigation.ts';
import { guides } from './content.ts';
import { guideTopics } from './topics.ts';

const texts = Object.values(guides).flatMap(guide =>
  [guide.subtitle, ...guide.needs, ...guide.steps.flatMap(step => [step.title, step.detail]), guide.tip]);

test('every button, option or screen named in a tutorial still exists', () => {
  const root = new URL('../../', import.meta.url);
  const interfaceCode = readdirSync(root, { recursive: true, encoding: 'utf8' }).filter(file =>
    /\.tsx?$/.test(file) && !/\.test\.ts$/.test(file) && !/features[\\/](guides|assistant)[\\/]/.test(file))
    .map(file => readFileSync(new URL(file.replaceAll('\\', '/'), root), 'utf8')).join('\n');
  const named = new Set(texts.flatMap(text => [...text.matchAll(/“([^”]+)”/g)].map(match => match[1])));
  assert.ok(named.size > 50);
  assert.deepEqual([...named].filter(name => !interfaceCode.includes(name)), []);
});

test('the English tutorials use the names of the English interface', () => {
  const english = catalog();
  const outside = Object.entries(english).filter(([text]) => !texts.includes(text)).map(([, translated]) => translated).join('\n');
  const named = texts.flatMap(text => [...english[text].matchAll(/“([^”]+)”/g)].map(match => match[1]));
  assert.deepEqual([...new Set(named)].filter(name => name !== 'Workspace' && !outside.includes(name)), []);
});

test('every module has a tutorial that leads to it', () => {
  const targets = new Set(Object.values(guides).map(guide => guide.target));
  assert.deepEqual(navigation.map(item => item.id).filter(id => id !== 'overview' && id !== 'guides' && !targets.has(id)), []);
  assert.deepEqual(Object.keys(guides).sort(), guideTopics.map(topic => topic.id).sort());
});
