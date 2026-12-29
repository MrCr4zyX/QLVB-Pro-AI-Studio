const PROMPT_ID = 'qlvb-update-prompt';

/** Small bar outside the React tree; the page reloads only after the user agrees. */
export function showUpdatePrompt(onAccept: () => void): void {
  if (document.getElementById(PROMPT_ID)) return;

  const bar = document.createElement('div');
  bar.id = PROMPT_ID;
  bar.setAttribute('role', 'status');
  bar.style.cssText =
    'position:fixed;left:12px;right:12px;bottom:calc(84px + env(safe-area-inset-bottom,0px));' +
    'z-index:100000;max-width:420px;margin:0 auto;display:flex;align-items:center;gap:8px;' +
    'padding:10px 12px;border-radius:12px;background:#1e293b;color:#fff;font-size:14px;' +
    'box-shadow:0 8px 24px rgba(0,0,0,.25)';

  const text = document.createElement('span');
  text.textContent = 'Có phiên bản mới. Lưu nội dung đang nhập trước khi cập nhật.';
  text.style.flex = '1';

  const button = (label: string, background: string, onClick: () => void) => {
    const el = document.createElement('button');
    el.type = 'button';
    el.textContent = label;
    el.style.cssText = `border:0;border-radius:8px;padding:8px 12px;color:#fff;font-weight:600;background:${background}`;
    el.onclick = onClick;
    return el;
  };

  bar.append(
    text,
    button('Để sau', 'transparent', () => bar.remove()),
    button('Cập nhật', '#2563eb', () => {
      bar.remove();
      onAccept();
    }),
  );
  document.body.appendChild(bar);
}
