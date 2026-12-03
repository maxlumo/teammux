// Board #148 round 2 HOLD (validator-2 note 35, ruled 36): validator-2's rows, committed as the table
// (paths adjusted only): a retired job starts nothing more; a job's waiting is its entry's, for every host.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
const built=compileMount(new URL('./BoardTargetScopeWait.test.svelte',import.meta.url),[]);
test('waiting for an old record does not report waiting on a newly shown record',async context=>{
 const app=await(await built).mount(context,{modules:[],setup(w){w.localStorage.setItem('tmux_transfer_limit','1');(w as any).fetch=async()=>new Response(null,{status:201,headers:{'Upload-Offset':'3'}});}});
 const att=(app.window as any).__att;const held=await att.slots.acquire();let staged:Promise<unknown>|undefined;
 try{
  staged=att.stager.stage([new app.window.File(['abc'],'notes.txt',{type:'text/plain'})]);for(let i=0;i<12;i++)await app.flush();
  assert.equal(att.slots.waiting,1);assert.equal(app.document.querySelector('.waiting .pend-why')?.textContent,'Waiting for a transfer slot','control: the original record waits');
  att.show('q');for(let i=0;i<12;i++)await app.flush();
  assert.equal(app.document.querySelector('.attaching')!.textContent,'idle','control: the shown record has no pending job');
  assert.equal(app.document.querySelector('.waiting .pend-why')?.textContent,undefined,'waiting belongs to the queued job record, not any editor this stager later shows');
 }finally{held();await staged;await app.close();}
});
