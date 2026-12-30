const buttons = document.querySelectorAll(".selector button");
for (const button of buttons) {
  button.addEventListener("click", () => {
    for (const choice of buttons) {
      choice.setAttribute("aria-pressed", String(button === choice));
      document.getElementById(choice.getAttribute("aria-controls")).hidden = button !== choice;
    }
  });
}

const menu = document.querySelector(".toggle");
if (menu) {
  const nav = document.querySelector("#guide-nav");
  const toggle = open => {
    nav.classList.toggle("open",open);
    menu.setAttribute("aria-expanded",String(open));
    menu.textContent=open ? "Close" : "Menu";
  };
  menu.onclick=()=>toggle(!nav.classList.contains("open"));
  nav.onclick=()=>toggle(false);
  document.addEventListener("keydown",event=>{
    if(event.key==="Escape" && nav.classList.contains("open")){
      toggle(false);
      menu.focus();
    }
  });
}

const dialog = document.querySelector("dialog");
if (dialog) {
  const results = dialog.querySelector("#results");
  const input = dialog.querySelector("input");
  let index;
  const search = () => {
    results.replaceChildren();
    const words=input.value.trim().toLowerCase().split(/\s+/);
    const hits=index.filter(([,label,title])=>words.every(w=>(label+" "+title).toLowerCase().includes(w)));
    for(const [href,label,title] of hits.slice(0,40)) {
      const link = document.createElement("a");
      const section = document.createElement("small");
      section.textContent=label;
      link.href=href;
      link.append(section,title);
      link.onclick=()=>dialog.close();
      results.append(link);
    }
    if(!hits.length) results.textContent="No matching headings. Try a shorter search.";
    results.scrollTop=0;
  };
  const open = async () => {
    dialog.showModal();
    input.value="";
    try {
      index ??= await (await fetch("/search.json")).json();
      search();
    } catch {
      results.textContent="Search is unavailable. Use the guide menu to browse.";
    }
  };
  input.oninput=()=>{if(index) search()};
  input.onkeydown=event=>{
    if(event.key==="Enter" || event.key==="ArrowDown") {
      event.preventDefault();
      const first = results.querySelector("a");
      if(event.key==="Enter") first?.click();
      else first?.focus();
    }
  };
  document.querySelector("[data-search]").onclick=open;
  document.addEventListener("keydown",event=>{
    if(event.key==="/" && !dialog.open && !event.altKey && !event.ctrlKey && !event.metaKey){
      event.preventDefault();
      open();
    }
  });
}

const copySetup = document.querySelector("#copy-setup");
if (copySetup) {
  const prompt = document.querySelector("#setup-text");
  copySetup.hidden = false;
  let reset;
  copySetup.onclick = async () => {
    clearTimeout(reset);
    try {
      await navigator.clipboard.writeText(prompt.textContent);
      copySetup.textContent = "Copied!";
    } catch {
      const range = document.createRange();
      range.selectNodeContents(prompt);
      const selection = window.getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
      copySetup.textContent = "Copy selected text";
    }
    reset = setTimeout(() => { copySetup.textContent = "Copy prompt"; }, 3000);
  };
}
