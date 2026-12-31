export function landing({docsUrl,repo,arrow}) {
  const examples = [
    ["Orders","Build an order form for the warehouse. Let us save drafts and send orders to Finance for approval.","orders","The warehouse order form with a draft for Northwind Supply","Explore the Orders example",repo+"/tree/main/examples/orders"],
    ["Coffee calculator","Make a coffee calculator. I want to change the amount of water and see how many grams of beans to grind.","coffee","Coffee calculator showing a recipe for the selected ratio","Build this in chat",docsUrl+"/getting-started/#publish-a-coffee-calculator"],
  ];
  return `<main id="main">
<section class="hero wrap">
  <div class="pitch">
    <a class="source-link" href="${repo}/blob/main/LICENSING.md">Open source <span>AGPLv3 ${arrow}</span></a>
    <h1>Talk apps<br>into existence<span>.</span></h1>
    <p>Tell your AI assistant what you need at work. Open the app, try it, then ask for changes in the same chat. IT manages access to every app in one place.</p>
    <div class="actions"><a class="button" href="${docsUrl}/getting-started/">Build your first app <span>→</span></a><a class="text-link" href="#setup">Set up with AI ↓</a></div>
  </div>
  <div class="drawing"><img width="320" height="450" src="/brand/stack.svg" alt="An app running on a Toolsite server above its database"></div>
</section>
<section class="demo" id="examples"><div class="wrap">
  <div class="section-head"><h2>Start with a request.</h2>
  <div class="selector" role="group" aria-label="Example app">${examples.map(([name],i)=>`<button aria-pressed="${!i}" aria-controls="demo-${i}">${name}</button>`).join("")}</div></div>
  ${examples.map(([,prompt,img,alt,action,url],i)=>`<div id="demo-${i}" class="sample" ${i?'hidden':''}>
  <div><blockquote>“${prompt}”</blockquote><a class="text-link" href="${url}">${action} ${arrow}</a></div>
  <img loading="lazy" src="/${img}.png" alt="${alt}"></div>`).join("")}
</div></section>
<section class="manage wrap"><div><h2>One sign-in for every team’s apps.</h2>
  <p>Give warehouse staff access to the order form, let Finance review orders and choose who can change the app. When someone moves teams, update their access in Toolsite.</p>
  <p>SSO is included. Set permissions for a whole project or for just one app.</p>
  <p>Toolsite is open source. You can keep your own apps private or sell them under your own license. <a href="${repo}/blob/main/LICENSING.md">Read the app exception</a>.</p>
  <a class="text-link" href="${docsUrl}/reference/#projects-and-scopes">See how permissions work ${arrow}</a></div>
  <img src="/apps.png" alt="Toolsite dashboard with apps organized by team" loading="lazy">
</section>
<section class="start" id="setup"><div class="wrap"><h2>Set up Toolsite with AI.</h2>
  <p>Paste this prompt into your assistant. It’ll help you choose between your computer and a server.</p>
  <div class="setup-prompt">
    <p id="setup-text">Read https://toolsite.ai/start.md and walk me through self-hosting Toolsite. Ask one question at a time and help me connect my AI assistant.</p>
    <button hidden class="button" id="copy-setup" aria-live="polite">Copy prompt</button>
  </div>
  <div class="actions"><a class="text-link" href="/start.md">Read the agent guide ${arrow}</a><a class="text-link" href="${docsUrl}/deploy/">Choose a host ${arrow}</a><a class="text-link" href="${docsUrl}/plugins/">Connect your assistant ${arrow}</a></div>
</div></section></main>`;
}
