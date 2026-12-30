'use strict';
const $=id=>document.getElementById(id);
function theme(){
  try{
    const v=localStorage.getItem('toolsite.theme');
    document.documentElement.style.colorScheme=['light','dark'].includes(v)?v:'';
  }catch{}
}
theme();
addEventListener('storage',theme);
const fmtTime=n=>String(Math.floor(n/60)).padStart(2,'0')+':'+String(n%60).padStart(2,'0');
const usd=n=>n.toLocaleString('en-US',{style:'currency',currency:'USD',maximumFractionDigits:0});
function csv(name,rows){
  const url=URL.createObjectURL(new Blob([rows.map(r=>r.join(',')).join('\r\n')],{type:'text/csv'}));
  const a=document.createElement('a');
  a.href=url;a.download=name+'.csv';a.click();setTimeout(()=>URL.revokeObjectURL(url),2000);
}
function stats(items){
  $('stats').innerHTML=items.map(([label,value,warn])=>'<div><span>'+label+'</span><strong class="'+(warn?'bad':'')+'">'+value+'</strong></div>').join('');
}
function setup(tool,example,initial,render,exportRows){
  const app=document.body.dataset.app;
  const args={...initial};
  $('nav').innerHTML='<a href="/">← Apps</a><span class="brand"><img alt="" src="/icon/'+app+'">'+document.title+'</span><span class="grow"></span><small>Sample data</small><button id="connect">Connect AI</button><a href="/account">Account</a>';
  document.querySelector('main').insertAdjacentHTML('beforeend','<footer><span>Sample data · Changes last until you reload.</span><a href="https://github.com/bherbruck/toolsite/tree/demo/toolsite-ai/demo">View source ↗</a></footer>');
  document.body.insertAdjacentHTML('beforeend','<dialog id="mcp"><h2>Connect to '+document.title+'</h2><p>Use this app’s read-only tool with Claude or ChatGPT. Sign in with your Toolsite Demo account when prompted.</p><label for="endpoint">MCP server URL</label><input id="endpoint" readonly><div class="actions"><button id="copy">Copy URL</button><a id="claude" rel="noopener noreferrer" target="_blank">Add to Claude ↗</a><a id="chat" href="https://chatgpt.com/plugins" rel="noopener noreferrer" target="_blank">ChatGPT ↗</a></div><p id="copied" role="status"></p><p>In ChatGPT, choose Add custom MCP server, paste the URL and select OAuth.</p><p>Try asking “'+example+'”</p><form method="dialog"><button>Close</button></form></dialog>');
  const url=location.origin+'/p/'+app+'/mcp';
  $('endpoint').value=url;
  $('claude').href='https://claude.ai/customize/connectors?modal=add-custom-connector&connectorName='+encodeURIComponent('Toolsite '+document.title)+'&connectorUrl='+encodeURIComponent(url);
  $('connect').onclick=()=>$('mcp').showModal();
  $('chat').onclick=$('copy').onclick=async()=>{
    try{await navigator.clipboard.writeText(url);$('copied').textContent='URL copied.'}
    catch{$('endpoint').select();$('copied').textContent='Copy the selected URL.'}
  };
  let timer,version=0,result,controller;
  const controls=[...document.querySelectorAll('[data-field]')];
  function update(patch={},wait=0){
    Object.assign(args,patch);
    for(const el of controls){
      const value=args[el.dataset.field];
      if(el.type==='checkbox')el.checked=value;
      else el.value=value;
      const out=$(el.dataset.field+'Out');
      if(out)out.textContent=el.dataset.format==='time'?fmtTime(value):el.dataset.format==='usd'?usd(value):value+(el.dataset.unit||'');
    }
    clearTimeout(timer);
    const run=++version;
    controller?.abort();
    $('export').disabled=true;
    $('message').textContent='';
    $('stats').setAttribute('aria-busy','true');
    timer=setTimeout(async()=>{
      controller=new AbortController();
      try{
        const r=await fetch('./api/tools/'+tool,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({arguments:args}),signal:controller.signal});
        if(!r.ok||r.redirected)throw Error(String(r.status));
        const data=await r.json();
        if(run!==version)return;
        render(data,args,update);
        result=data;
        $('export').disabled=false;
      }catch(e){
        if(run===version){
          $('message').innerHTML='Could not refresh the model. <button id="retry">Retry</button> or <a href="/auth/login?next=/p/'+app+'/">sign in again</a>.';
          $('retry').onclick=()=>update();
        }
      }finally{if(run===version)$('stats').removeAttribute('aria-busy')}
    },wait);
  }
  for(const el of controls)el.oninput=()=>update({[el.dataset.field]:el.type==='checkbox'?el.checked:el.dataset.string!==undefined?el.value:Number(el.value)},el.type==='range'?110:0);
  $('reset').onclick=()=>update(initial);
  $('export').onclick=()=>csv(app,exportRows(result));
  update();
  return update;
}
