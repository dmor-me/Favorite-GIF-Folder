const {spawn}=require('node:child_process');
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const helper=process.argv[2];if(!helper)throw Error('Pass the compatible yapfast-plugins.exe path');
const root=path.resolve(__dirname,'..'),plugin='io.github.dmor-me.favorite-gif-folders';
const child=spawn(helper,['run'],{env:{RAYON_NUM_THREADS:'2'},windowsHide:true,stdio:['pipe','pipe','pipe']});
let buffer=Buffer.alloc(0),seq=0,account='account-one',browser,draws=0,failed,unsupported=false,delayFavorites=true,denyWrite=false,denySend=false,importText=null,exported=null,sent=[],notices=[],buttons=[],storage=new Map(),reports=[],stderr='';
child.stderr.on('data',b=>stderr+=b);child.on('error',e=>failed=e);
function send(payload,kind=2){const b=Buffer.from(JSON.stringify(payload)),h=Buffer.alloc(13);assert(b.length<=1048576);h.writeUInt32LE(b.length);h[4]=kind;h.writeBigUInt64LE(BigInt(++seq),5);child.stdin.write(Buffer.concat([h,b]));}
let heldAccounts, heldView;
function reply(m,answer){send({t:'return',plugin,call:m.call,answer},3);}
function respond(m){const {method,payload:p}=m.request;let value=null,answer;
 switch(method){
 case 'ui.features':if(unsupported){answer='unsupported';break;}value={media_browser:1,gif_favorites:1,json_files:1};break;
 case 'account.me':
    value={id:account,name:'Test account'};
    if(heldAccounts){heldAccounts.push([m,{ok:value}]);return;}
    break;
 case 'settings.get':value=p.key==='hover_only'?false:true;break;
 case 'settings.on_change':value={changed:{}};break;
 case 'storage.get':
    value=storage.get(p.key)??null;
    if(heldView===null&&p.key.startsWith('ui:')){heldView=[m,{ok:value}];return;}
    break;
 case 'storage.set':if(denyWrite){denyWrite=false;answer={error:{message:'Test storage is full'}};break;}storage.set(p.key,p.value);break;
 case 'storage.delete':storage.delete(p.key);break;
 case 'ui.set_slot':buttons.push(p.slot);if(p.slot==='composer')assert.equal(p.tree.rows[0].cells[0].src,'icon:gif-collections');break;
 case 'ui.open_dialog':browser=p.tree.media_browser;draws++;assert(browser.cards.length<=200);assert(Buffer.byteLength(JSON.stringify(p))<1040000);break;
 case 'ui.clear_slot':browser=null;break;
 case 'ui.notice':notices.push(p.text);break;
 case 'timers.after':setTimeout(()=>send({t:'event',plugin,events:[]}),p.interval_ms);break;
 case 'gifs.favorites':{if(delayFavorites){delayFavorites=false;value={loaded:false,total:0,items:[]};break;}const total=account==='account-one'?2400:3;value={loaded:true,total,offset:p.offset,items:Array.from({length:Math.max(0,Math.min(p.limit,total-p.offset))},(_,i)=>{const n=p.offset+i;return {url:`https://media.tenor.com/${account}-${n}.gif`,src:`https://media.tenor.com/${account}-${n}.gif`,name:`Cat ${n}`,video:false,order:n};})};break;}
 case 'files.open_text':value=importText;break;
 case 'files.save_text':exported=p.text;value=true;break;
 case 'messages.send':case 'composer.insert':if(denySend){denySend=false;answer={denied:{reason:'Test send denied'}};break;}sent.push({method,...p});value={id:'sent'};break;
 default:throw Error(`Unexpected host method: ${method}`);
 }
 send({t:'return',plugin,call:m.call,answer:answer??{ok:value}},3);
}
child.stdout.on('data',chunk=>{try{buffer=Buffer.concat([buffer,chunk]);while(buffer.length>=13&&buffer.length>=13+buffer.readUInt32LE(0)){const size=buffer.readUInt32LE(0),m=JSON.parse(buffer.subarray(13,13+size));buffer=buffer.subarray(13+size);if(m.t==='call')respond(m);else if(m.t==='fault')throw Error(JSON.stringify(m));else reports.push(m);}}catch(e){failed=e;}});
async function until(fn,label){const end=Date.now()+20000;while(!fn()){if(failed)throw failed;if(Date.now()>end)throw Error(`Timed out: ${label}; notices=${JSON.stringify(notices)}; stderr=${stderr}`);await new Promise(r=>setTimeout(r,10));}}
async function settle(){await new Promise(r=>setTimeout(r,180));if(failed)throw failed;}
function click(id,value='',slot='dialog'){
    send({t:'input',plugin,input:{kind:'widget',slot,id,value,subject:'room-test'}});
}
async function action(id,value='',slot='dialog'){click(id,value,slot);await settle();}
async function barrier(){
    const previous=reports.filter(m=>m.t==='event_done').length;
    send({t:'event',plugin,events:[]});
    await until(()=>reports.filter(m=>m.t==='event_done').length>previous,'input barrier');
}
async function activate(){send({t:'activate',plugin,load:{wasm:path.join(root,'plugin.wasm'),memory_pages:1024,wasi:false}});await until(()=>reports.some(m=>m.t==='activated'),'activation');await settle();}
(async()=>{
 send({t:'hello',api:1},1);await until(()=>reports.some(m=>m.t==='ready'),'hello');await activate();assert(buttons.includes('composer'));assert(buttons.includes('gif_picker'));
 await action('open','','gif_picker');await until(()=>browser?.total===2400,'2400 favorites loaded from GIF-picker action');assert.equal(browser.pages,12);assert.equal(browser.cards.length,200);const first=browser.cards[0].id;
 await action('next-page');assert.equal(browser.page,1);assert.notEqual(browser.cards[0].id,first);await action('previous-page');
 await action('new-name','Reactions');await action('create');let folder=browser.folders.find(f=>f.name==='Reactions').id;
 await action('selection-mode');await action('toggle:'+first);await action('destination',folder);await action('assign-many');await action('navigation',folder);assert.equal(browser.total,1);
 await action('rename:'+folder);await action('edit-name','Replies');await action('save-name');assert(browser.folders.some(f=>f.name==='Replies'));
 await action('new-kind','category');await action('new-name','Favorites');await action('create');const cat=browser.categories.find(f=>f.name==='Favorites').id;
 await action('new-parent',cat);await action('move-category');assert(browser.navigation.find(n=>n.id===folder).indent);
 await action('export');assert(exported);const data=JSON.parse(exported);assert.equal(data.library.saved.length,2400);assert.equal(data.library.folders[0].urls.length,1);
 importText=exported;await action('import');assert.equal(browser.collections.length,2);assert.equal(browser.total,2400);assert.notEqual(browser.collection,'mine');
 await action('delete-collection');assert(browser.confirm_text);await action('confirm-delete');assert.equal(browser.collection,'mine');assert.equal(browser.collections.length,1);assert.equal(browser.total,2400);
 await action('new-kind','folder');await action('new-name','Must roll back');denyWrite=true;await action('create');assert(!browser.folders.some(f=>f.name==='Must roll back'));assert.match(browser.error,/storage is full/);
 importText='{bad';await action('import');assert.equal(browser.collections.length,1);assert.match(browser.error,/JSON export/);
 await action('navigation','all');await action('selection-mode');denySend=true;await action('pick:'+first);assert(browser);assert.match(browser.error,/send denied/);await action('draft:'+first);await until(()=>!browser,'draft closes panel');assert.equal(sent.at(-1).method,'composer.insert');assert.equal(sent.at(-1).room,'room-test');
 await action('open');await until(()=>browser?.total===2400,'reopen');account='account-two';await action('new-name','Wrong account');assert(!browser);await action('open');await until(()=>browser?.total===3,'second account');assert.equal(browser.folders.length,1);
 account='account-one';await action('open');await until(()=>browser?.total===2400,'return to first account');assert(browser.folders.some(f=>f.name==='Replies'));assert(!browser.folders.some(f=>f.name==='Wrong account'));
 // Simulate the first click after an idle instance was unloaded. Let features
 // finish first, then deliver the click while the startup account reply is held.
 send({t:'unload',plugin});
 await settle();
 reports=[];
 buttons=[];
 browser=null;
 heldAccounts=[];
 heldView=null;
 await activate();
 await until(()=>heldAccounts.length===1&&buttons.includes('composer'),'startup with delayed account reply');
 click('open','','composer');
 await barrier();
 assert.equal(browser,null,'the gallery must wait for the account');
 reply(...heldAccounts.shift());
 await until(()=>Array.isArray(heldView),'saved folders loaded, settings reply held');
 await barrier();
 assert.equal(browser,null,'the gallery must wait for saved view settings');
 const earlyVerifications=heldAccounts;
 heldAccounts=undefined;
 // The startup race issued this verification before loading, then ignored its
 // reply while leaving the queued open stuck. Release it in that exact order.
 for(const verification of earlyVerifications)reply(...verification);
 reply(...heldView);
 heldView=undefined;
 await until(()=>browser?.total===2400,'one click opens the gallery after reactivation');
 assert.equal(earlyVerifications.length,0,'no verification overlaps startup');
 assert(browser.folders.some(f=>f.name==='Replies'),'saved folders restored before opening');
 fs.mkdirSync(path.join(root,'.build'),{recursive:true});fs.writeFileSync(path.join(root,'.build','runtime-tree.json'),JSON.stringify({media_browser:browser}));
 send({t:'unload',plugin});await settle();unsupported=true;notices=[];reports=[];await activate();await until(()=>notices.some(n=>n.includes('Enhanced build')),'unsupported host warning');
 console.log('PASS: real Wasm helper; asynchronous favorites/timer wake, 2,400 favorites, pagination, folders/categories, bulk move, rename, JSON export/import/delete, failed-write rollback, invalid import, denied-send feedback, shift-insert, account isolation, first click after idle with delayed startup replies, saved folders after reload, and unsupported-host warning.');
})().catch(e=>{console.error(e.stack);process.exitCode=1;}).finally(()=>child.kill());

