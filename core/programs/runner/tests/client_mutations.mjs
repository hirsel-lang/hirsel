import assert from 'node:assert/strict';
import {pathToFileURL} from 'node:url';

function replace(text, from, to) {
  const pattern = from.trim().split(/\s+/).map(word => word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('\\s+');
  const sites = text.match(new RegExp(pattern, 'g')) ?? [];
  assert.equal(sites.length, 1, 'mutation must name exactly one source site');
  return text.replace(sites[0], to);
}

export const controls = {
  replay_under_new_principal: ['lost_stream_fences_generation', text => replace(text,
    '    if (state.installation !== this.scope.installation || state.generation !== this.scope.generation) return;',
    '    if (state.generation !== this.scope.generation) return state;'), 'recovery-driver'],
  shared_stream: ['stream_lease', text => replace(text,
    'const lease = await storage.lock(streamLock(state, n), false);',
    'let lease = await storage.lock(streamLock(state, n), false);\n      if (!lease) lease = {lost: new Promise<void>(() => {}), release: async () => {}};'), 'persistence'],
  new_work_before_recovery: ['stream_lease', text => replace(text,
    'const idle = [...this.lanes.values()].filter(lane => !lane.record.pending && !lane.call && !kept.has(lane));',
    'const idle = [...this.lanes.values()].filter(lane => !lane.call && !kept.has(lane));')],
  treat_as_superseded: ['history_unavailable_retires', text => replace(text,
    "            else await this.retire(lane, 'LocallyUnknown');",
    "            else await this.completeCalls([{lane, outcome: {tag: 'LocallyUnknown'}, advance: true}]);")],
  drop_pending_answer: ['history_unavailable_retires', text => replace(text,
    "            else await this.retire(lane, 'LocallyUnknown');",
    "            else continue;")],
  retire_on_stale: ['history_unavailable_retires', text => replace(text,
    '      const lane = owner(this.streams, row);\n      if (!lane) continue;\n      const pending',
    "      const lane = owner(this.streams, row);\n      const first = this.lanes.values().next().value;\n      if (!lane && first && row.outcome.tag === 'Refused' && row.outcome.value.tag === 'HistoryUnavailable') { await this.retire(first, 'LocallyUnknown'); continue; }\n      if (!lane) continue;\n      const pending")],
  no_directory: ['lost_stream_fences_generation', text => replace(text,
    '  return state && intact(state) ? {state, reset: false}',
    '  if (state) state.directory = Object.keys(state.streams);\n  return state ? {state, reset: false}'), 'lanes'],
  advance_on_refusal: ['refused_p_reused', text => replace(text,
    'if (advance && p !== maxU64) record.next = p + 1n;',
    'if (p !== maxU64) record.next = p + 1n;'), 'lanes', /refused_p_reused/],
  send_then_commit: ['commit_before_send', text => {
    const send = 'for (const frame of window.frames(saved, room => access.cursors(room, false))) host.send(frame);';
    const patch = '    const committed = host.patch(records, edits);\n    return committed === true ? commit() : committed.then(ok => ok ? commit() : undefined);';
    return replace(replace(text, send, ''), patch, '    ' + send.replace('saved', 'starts') + '\n' + patch);
  }, 'ordered-store'],
  settle_each_reply: ['adjacent_replies_share_a_durable_completion', text => replace(text,
    '      adjacent.push(frame);',
    '      adjacent.push(frame);\n      const settled = receive.settle(adjacent);\n      if (settled instanceof Promise) return settled.then(() => { empty(adjacent); return this.drain(batch, i + 1); });\n      empty(adjacent);'), 'inbox', /adjacent_replies_share_a_durable_completion/],
  delay_invalidation_until_loss_recorded: ['L_D1e_invalidate_before_replacement', text => replace(text,
    "          ...teardown, {tag: 'RecordLoss'});",
    "          ...teardown.filter(action => action.tag !== 'ClearSubscriptions'), {tag: 'RecordLoss'});"), 'state'],
  backoff_reset_at_welcome: ['backoff_requires_stable_session', text => replace(text,
    'const accepted = {...phase, credential:',
    'const accepted = {...phase, backoff: initialBackoff, credential:'), 'state'],
  collapse_delivery_versions: ['adjacent_replies_share_a_durable_completion', text => replace(text,
    '      const settled = this.settle(rows, through, undefined, undefined, rowCount);',
    '      for (let i = 0; i < rowCount; ++i) rows[i].version = frames[unitCount - 1].values[0];\n      const settled = this.settle(rows, through, undefined, undefined, rowCount);'),
    'ordered', /adjacent_replies_share_a_durable_completion/],
  reuse_decided_refusal: ['refused_p_reused', text => replace(text,
    '          through.set(claim, row.position);',
    "          if (outcome.tag !== 'Refused') through.set(claim, row.position);"), 'ordered'],
  publish_valid_prefix: ['batch_complete', text => replace(text,
    '        if ((!sub.image || sub.restored) && !initialized.has(sub)) return;',
    '        if ((!sub.image || sub.restored) && !initialized.has(sub)) continue;'), 'subscriptions'],
  resend_on_mismatch: ['request_mismatch_fences', text => replace(text,
    "if (refusal.tag === 'RequestMismatch') await this.fence('RequestMismatch', lane, this.phase.epoch, deliveryVersion);",
    "if (refusal.tag === 'RequestMismatch') await this.retryPending(lane, true);")],
  mask_marked_refusal: ['http_403_forbidden_keeps_key_and_credential', text => replace(text,
    "  if (reply.status === 403 && refusal === 'not_allowed')",
    "  if (reply.status === 403 && reply.body === '') return {tag: 'Forbidden'};\n  if (reply.status === 403 && refusal === 'not_allowed')"), 'delivery'],
  resend_forbidden: ['http_403_forbidden_keeps_key_and_credential', text => replace(text,
    'if (!row || lane.forbidden || ', 'if (!row || '), 'lanes'],
  advance_on_mismatch: ['request_mismatch_fences', text => replace(text,
    "if (refusal.tag === 'RequestMismatch') await this.fence('RequestMismatch', lane, this.phase.epoch, deliveryVersion);",
    "if (refusal.tag === 'RequestMismatch') await this.completeCalls([{lane, outcome, deliveryVersion, advance: true}]);")],
};

export const corpusControls = {
  send_then_commit: ['corpus_ordered_units', /the client sends each call once|allocated prefix is durable/],
  settle_each_reply: ['corpus_adjacent_replies', /adjacent replies share one durable completion/],
  reuse_decided_refusal: ['corpus_equal_versions', /a decided position is durably settled/],
  collapse_delivery_versions: ['corpus_adjacent_replies', /each reply frame is delivered under its own version/],
  publish_valid_prefix: ['corpus_malformed_peers', /zero partial publication/],
};

async function reject(codec, name, law, message, corpus, generated) {
  const {laws} = await import('./client.mjs');
  const control = controls[name];
  assert(control, `unknown control ${name}`);
  const target = control[2] ?? 'live';
  let applied = false;
  await assert.rejects(laws(codec, law, (module, text) => {
    if (module !== target) return text;
    applied = true;
    return control[1](text);
  }, undefined, undefined, corpus, generated), error => {
    assert(error instanceof assert.AssertionError && (!message || message.test(error.message)),
      `${name} must fail ${law} at ${message ?? 'its assertion'}, got ${error.stack}`);
    return true;
  });
  assert(applied);
  console.error(`${name}: REJECTED by ${law}${message ? ' at ' + message : ''}`);
}

export async function corpusMutations(codec, corpus, names, generated) {
  if (names.includes('all')) names = Object.keys(corpusControls);
  for (const name of names) {
    const [law, message] = corpusControls[name] ?? [];
    assert(law, `unknown corpus control ${name}`);
    await reject(codec, name, law, message, corpus, generated);
  }
}

export async function mutations(codec, names) {
  assert(names.length > 0 && names.length <= 3, 'run at most three mutation controls per invocation');
  for (const name of names) {
    const [law, , , message] = controls[name] ?? [];
    assert(law, `unknown control ${name}`);
    await reject(codec, name, law, message);
  }
  return {cases: names.length};
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const {Frame} = await import(pathToFileURL(process.argv[2]).href);
  console.log(await mutations(Frame, process.argv.slice(3)));
}
