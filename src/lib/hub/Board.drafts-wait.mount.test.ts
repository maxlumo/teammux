// Board #148 round 1 HOLD (validator-2 note 28, ruled 29): validator-2's door rows, committed as the
// table (paths adjusted only). Identity and lifetime: a record's epoch, a job's own entry, the
// paste-time caret of the live editor, keys as data, the store-owned stager's truthful waiting.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
const built=compileMount(new URL('./BoardTargetWait.test.svelte',import.meta.url),[]);
test('store-owned Board stager says Waiting while no transfer slot exists (#134)',async context=>{
 const app=await(await built).mount(context,{modules:[],setup(w){w.localStorage.setItem('tmux_transfer_limit','1');(w as any).fetch=async()=>new Response(null,{status:201,headers:{'Upload-Offset':'3'}});}});
 const att=(app.window as any).__att;const held=await att.slots.acquire();let staged:Promise<unknown>|undefined;
 try{
  staged=att.stager.stage([new app.window.File(['abc'],'notes.txt',{type:'text/plain'})]);for(let i=0;i<12;i++)await app.flush();
  assert.equal(att.slots.waiting,1,'actual shared limiter has this upload queued');assert.equal(att.log.length,0,'no upload session begun');assert.equal(att.stager.attaching,true,'control: still blocked');
  assert.equal(app.document.querySelector('.waiting .pend-why')?.textContent,'Waiting for a transfer slot','Board retains truthful waiting state, not Uploading');
 }finally{held();await staged;await app.close();}
});
