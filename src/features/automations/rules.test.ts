import assert from 'node:assert/strict';
import test from 'node:test';
import {
  clockText, conditionProblem, describeConditions, describeDays, describeSeconds, describeTask, describeTrigger, moved, newCondition,
  newTask, newTrigger, noSources, parseClock, taskLabels, taskProblem, templates, tone, triggerLabels, triggerProblem, conditionLabels,
  type Condition, type Sources, type Task, type Trigger,
} from './rules.ts';

const sources: Sources = {
  ...noSources,
  devices: [{ id: 'aa', label: 'PC Gamer' }],
  networks: [{ id: 'n1', label: 'Casa' }],
  folders: [{ id: 'f1', label: 'Downloads' }],
  applications: [{ id: 'p1', label: 'Discord' }],
};

test('days and times read naturally', () => {
  assert.equal(describeDays([6, 5, 4, 3, 2, 1, 0]), 'todo dia');
  assert.equal(describeDays([5, 1, 2, 4, 3]), 'de segunda a sexta');
  assert.equal(describeDays([6, 0]), 'sábado e domingo');
  assert.equal(describeDays([3, 1]), 'segunda, quarta');
  assert.equal(clockText(8 * 60 + 5), '08:05');
  assert.equal(parseClock('08:05'), 485);
  for (const text of ['', '24:00', '08:60', 'x']) assert.equal(parseClock(text), undefined);
  assert.deepEqual([45, 90, 120, 3600].map(describeSeconds), ['45 s', '1 min 30 s', '2 min', '1 h']);
});

test('a device that stops answering is never described as turned off', () => {
  const trigger: Trigger = { type: 'device', device: 'aa', reachable: false };
  assert.equal(describeTrigger(trigger, sources), 'Quando PC Gamer parar de responder');
  assert.equal(describeTrigger({ ...trigger, device: 'zz' }, sources), 'Quando computador não pareado parar de responder');
});

test('technical identifiers never appear in the words of a rule', () => {
  const id = 'c'.repeat(64);
  const tasks: Task[] = [
    { type: 'sendFile', device: id, file: { folder: id, path: 'pasta secreta/nota.txt' } },
    { type: 'openApplication', application: id }, { type: 'launchGame', game: id },
    { type: 'openProject', project: id, editor: true }, { type: 'wakeThrough', relay: id, target: id },
    { type: 'requestFile', device: id, entity: id, title: 'relatório.pdf' },
  ];
  const words = [
    ...tasks.map(task => describeTask(task, sources)),
    describeTrigger({ type: 'fileAdded', folder: id }, sources), describeTrigger({ type: 'network', network: id, connected: true }, sources),
  ];
  assert.ok(words.every(text => !text.includes(id) && !text.includes('secreta')), words.join('\n'));
  assert.ok(words[0].includes('nota.txt'));
});

test('groups read as alternatives of conditions that hold together', () => {
  const groups: Condition[][] = [
    [{ type: 'network', network: 'n1', connected: true }, { type: 'power', plugged: true }],
    [{ type: 'program', process: 'jogo.exe', running: false }],
  ];
  assert.equal(describeConditions(groups, sources), 'Na rede: Casa e ligado na tomada, ou jogo.exe fechado');
});

test('new pieces choose alone only when there is a single option, and say what is missing', () => {
  assert.equal(triggerProblem(newTrigger('network', sources)), undefined);
  assert.equal(triggerProblem(newTrigger('network', noSources)), 'Escolha uma rede conhecida.');
  const many = { ...sources, devices: [...sources.devices, { id: 'bb', label: 'Avell' }] };
  assert.equal(conditionProblem(newCondition('device', many)), 'Escolha um computador pareado.');
  assert.equal(triggerProblem({ type: 'program', process: 'C:\\jogos\\a.exe', opened: true }), 'Informe só o nome do programa, sem o caminho.');
  // Todo tipo mostrado no editor pode ser criado e descrito.
  for (const type of Object.keys(triggerLabels) as Trigger['type'][]) assert.ok(describeTrigger(newTrigger(type, noSources), noSources));
  for (const type of Object.keys(conditionLabels) as Condition['type'][]) assert.ok(describeConditions([[newCondition(type, noSources)]], noSources));
  for (const type of Object.keys(taskLabels) as Task['type'][]) assert.ok(describeTask(newTask(type, noSources), noSources));
});

test('only the new-file trigger lets a send go without a chosen file', () => {
  const send = newTask('sendFile', sources);
  assert.equal(taskProblem(send, { type: 'fileAdded', folder: 'f1' }), undefined);
  assert.equal(taskProblem(send, { type: 'manual' }), 'Escolha o arquivo.');
});

test('templates start as drafts, and the one that sends a file asks first', () => {
  assert.equal(templates.length, 4);
  for (const template of templates) {
    const draft = template.build(sources);
    assert.equal(draft.id, null);
    assert.ok(draft.steps.length && draft.name);
  }
  const download = templates.find(template => template.id === 'download')!.build(sources);
  assert.deepEqual(download.steps.map(step => step.task.type), ['confirm', 'sendFile']);
  assert.ok(download.steps.every(step => step.onError === 'stop'));
});

test('steps move inside the list, and only real results look good', () => {
  assert.deepEqual(moved(['a', 'b', 'c'], 2, 0), ['c', 'a', 'b']);
  assert.deepEqual(moved(['a', 'b'], 0, -1), ['a', 'b']);
  assert.deepEqual(['completed', 'skipped', 'loop', 'desconhecido'].map(tone), ['good', 'neutral', 'bad', 'neutral']);
});
