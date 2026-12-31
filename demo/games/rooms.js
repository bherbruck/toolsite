const $ = (id) => document.getElementById(id);
export function roomMenu(dialog, releaseAll, connect, getCode) {
  $('room').onclick = () => {
    releaseAll();
    const code = getCode();
    $('roomName').textContent = code
      ? 'Room code · ' + code
      : 'You’re in a public match. Start a room to invite friends.';
    $('copy').hidden = !code;
    $('public').hidden = !code;
    $('copy').textContent = 'Copy invite link';
    dialog.showModal();
  };
  function change(value) {
    history.replaceState(null, '', location.pathname + (value ? '#' + value : ''));
    dialog.close();
    connect();
  }
  $('create').onclick = () => {
    change(crypto.randomUUID().slice(0, 8));
    $('room').click();
  };
  $('public').onclick = () => change('');
  $('join').onsubmit = (e) => {
    e.preventDefault();
    change($('code').value.toLowerCase());
  };
  $('copy').onclick = async () => {
    try {
      await navigator.clipboard.writeText(location.href);
      $('copy').textContent = 'Link copied';
    } catch {
      $('roomName').textContent = location.href;
    }
  };
}
