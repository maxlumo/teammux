// Board #148 round 2 HOLD (validator-2 note 35, ruled 36): validator-2's rows, committed as the table
// (paths adjusted only): a retired job starts nothing more; a job's waiting is its entry's, for every host.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
const built=compileMount(new URL('./BoardTargetScopeWait.test.svelte',import.meta.url),[]);
test('a twin showing the SAME store-owned queued job also reports waiting truthfully',async context=>{
 const app=await(await built).mount(context,{modules:[],setup(w){w.localStorage.setItem('tmux_transfer_limit','1');(w as any).fetch=async()=>new Response(null,{status:201,headers:{'Upload-Offset':'3'}});}});
 const att=(app.window as any).__att;const held=await att.slots.acquire();let staged:Promise<unknown>|undefined;
 try{
  staged=att.stager.stage([new app.window.File(['abc'],'notes.txt',{type:'text/plain'})]);for(let i=0;i<12;i++)await app.flush();
  assert.equal(att.slots.waiting,1,'actual app limiter has the queued job');
  assert.equal(att.log.length,0,'no upload session has begun');
  assert.equal(app.document.querySelector('.waiting .pend-why')?.textContent,'Waiting for a transfer slot','control: starting stager knows waiting');
  assert.equal(app.document.querySelector('.attaching-twin')!.textContent,'attaching','control: twin sees the same pending job');
  assert.equal(app.document.querySelector('.waiting-twin .pend-why')?.textContent,'Waiting for a transfer slot','the job is waiting, not Uploading, in every host that shows it');
 }finally{held();await staged;await app.close();}
});
