import { useEffect, useRef } from 'preact/hooks';
import type { ComponentChildren } from 'preact';

export interface ConfirmSpec {
  title: string;
  body: ComponentChildren;
  confirm: string;
  cancel: string;
  /** danger：红色确认按钮；primary：琥珀色 */
  tone: 'primary' | 'danger';
  onConfirm(): void;
}

/** 游戏内的确认框，替代浏览器原生 confirm()。Esc 或点遮罩取消。 */
export function ConfirmDialog({ spec, onClose }: { spec: ConfirmSpec; onClose(): void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const cancelBtn = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const d = ref.current!;
    d.showModal();
    // 默认焦点放在「取消」上：这两个操作都会直接结束这一局
    cancelBtn.current?.focus();
    return () => d.close();
  }, []);

  return (
    <dialog
      ref={ref}
      class={`confirm ${spec.tone}`}
      aria-labelledby="confirm-title"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onClick={(e) => {
        if (e.target === ref.current) onClose();
      }}
    >
      <div class="confirm-body">
        <h2 id="confirm-title">{spec.title}</h2>
        <div class="confirm-text">{spec.body}</div>
        <div class="confirm-actions">
          <button ref={cancelBtn} class="ghost" onClick={onClose}>
            {spec.cancel}
          </button>
          <button
            class={spec.tone === 'danger' ? 'danger' : 'primary'}
            onClick={() => {
              onClose();
              spec.onConfirm();
            }}
          >
            {spec.confirm}
          </button>
        </div>
      </div>
    </dialog>
  );
}
