/**
 * @module modules/skin-batch/components/person-dialog
 * Hộp thoại áp mức da của một người cho mọi ảnh có người đó. Ba bước trong cùng một khung:
 *
 * 1. lần đầu trong dự án: nói rõ sẽ làm gì với khuôn mặt, rồi mới nhận diện (vài chục giây, có tiến độ, dừng được);
 * 2. lưới các khuôn mặt app cho là người này, đã chọn sẵn, kém chắc nhất đứng đầu; bấm vào mặt nhầm để bỏ ra. Bên dưới
 *    là các mặt hơi giống, chưa chọn;
 * 3. áp. Lựa chọn được nhớ, nên lần sau mở ra là đúng ngay.
 *
 * Áp xong thì hộp thoại đóng, việc còn lại hiện ở `SkinBatchDock`, hoàn tác được từ đó.
 */
import type { SkinLevel } from "@photo-auto/gl-pipeline";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { paAssetUrl } from "@/core/ipc";
import { Button, Icon, ProgressBar } from "@/core/ui";
import { useApplyPerson, useIdentify, usePeopleStatus, usePerson } from "../hooks/use-person";
import { faceKey, splitFaces, toggled } from "../lib/person";
import { isOn } from "../lib/plan";
import type { FaceAt, FoundFace, PeopleStatus } from "../types";
import { DialogShell } from "./dialog-shell";

/** Thuộc tính của {@link PersonSkinDialog}. */
export interface PersonSkinDialogProps {
  /** Khuôn mặt đang chọn ở màn Chỉnh màu. */
  of: FaceAt;
  /** Mức da của người đó. */
  skin: SkinLevel;
  /** Đóng hộp thoại. */
  onClose: () => void;
}

const count = (n: number) => n.toLocaleString("vi-VN");

/** Hộp thoại áp mức da cho một người; gắn vào cây khi mở, gỡ ra khi đóng. */
export function PersonSkinDialog({ of, skin, onClose }: PersonSkinDialogProps) {
  const status = usePeopleStatus(of.photoId);
  const { start, stop, forget } = useIdentify(of.photoId);
  /** Người dùng muốn xem kết quả với những ảnh nhận diện được, dù còn ảnh thiếu. */
  const [partial, setPartial] = useState(false);
  const s = status.data;
  const missing = s ? s.total - s.ready : 0;
  const busy = start.isPending || (s?.pending ?? 0) > 0;

  // Dự án đã nhận diện từ trước mà có thêm ảnh mới: người dùng đã đồng ý rồi, làm tiếp luôn, đúng một lần.
  const resumed = useRef(false);
  const { mutate: startNow } = start;
  useEffect(() => {
    if (!s || resumed.current) return;
    resumed.current = true;
    if (s.ready > 0 && missing > 0 && s.pending === 0) startNow();
  }, [s, missing, startNow]);

  const ready = s !== undefined && !busy && s.ready > 0 && (missing === 0 || partial);
  const error = status.error ?? start.error ?? stop.error ?? forget.error;

  return (
    <DialogShell title="Áp mức da cho người này" width="w-[600px]" onClose={onClose}>
      <p className="text-neutral-400 tabular-nums">
        Làm mịn {Math.round(skin.smooth)}, Đều màu {Math.round(skin.even)}. Người khác trong ảnh giữ
        nguyên.
      </p>
      {error ? <Problem>{error.message}</Problem> : null}
      {ready ? (
        <Review
          of={of}
          skin={skin}
          skipped={missing}
          onClose={onClose}
          onForget={() => {
            setPartial(false);
            forget.mutate();
          }}
          forgetting={forget.isPending}
        />
      ) : s ? (
        <Identify
          status={s}
          missing={missing}
          busy={busy}
          stopping={stop.isPending}
          onStart={() => startNow()}
          onStop={() => stop.mutate()}
          onSkip={() => setPartial(true)}
          onClose={onClose}
        />
      ) : (
        <div className="h-40" />
      )}
    </DialogShell>
  );
}

/** Bước nhận diện: giới thiệu, tiến độ, hoặc lỗi. */
function Identify({
  status: s,
  missing,
  busy,
  stopping,
  onStart,
  onStop,
  onSkip,
  onClose,
}: {
  status: PeopleStatus;
  missing: number;
  busy: boolean;
  stopping: boolean;
  onStart: () => void;
  onStop: () => void;
  onSkip: () => void;
  onClose: () => void;
}) {
  const failed = !busy && s.failed > 0;
  return (
    <>
      <div className="mt-4 flex min-h-24 flex-col justify-center gap-2 leading-5">
        {busy ? (
          <>
            <p role="status" className="text-neutral-100 tabular-nums">
              Đang so khuôn mặt {count(s.ready)}/{count(s.total)} ảnh
            </p>
            <ProgressBar value={s.total > 0 ? s.ready / s.total : 0} className="w-full" />
            <p className="text-[12.5px] text-neutral-400">
              Chỉ phải làm một lần cho mỗi dự án. Đóng hộp thoại thì việc này vẫn chạy tiếp.
            </p>
          </>
        ) : failed ? (
          <>
            <p className="text-neutral-100">{count(s.failed)} ảnh không nhận diện được.</p>
            <Problem>{s.error ?? "Không rõ lý do"}</Problem>
          </>
        ) : (
          <>
            <p className="text-neutral-100">
              App sẽ so khuôn mặt trong {count(missing)} ảnh để tìm những ảnh có người này. Bạn xem
              lại trước khi áp.
            </p>
            <p className="text-[12.5px] text-neutral-400">
              Dữ liệu khuôn mặt chỉ nằm trong thư mục dự án trên máy này, không gửi đi đâu, và xoá
              được bất cứ lúc nào.
            </p>
          </>
        )}
      </div>
      <div className="mt-3 flex justify-end gap-2">
        {busy ? (
          <Button disabled={stopping} onClick={onStop}>
            Dừng
          </Button>
        ) : (
          <>
            <Button variant="ghost" onClick={onClose}>
              Huỷ
            </Button>
            {s.ready > 0 ? (
              <Button onClick={onSkip}>Dùng {count(s.ready)} ảnh đã xong</Button>
            ) : null}
            <Button variant="primary" onClick={onStart}>
              {failed ? "Thử lại" : s.ready > 0 ? "Làm tiếp" : "Tìm người này"}
            </Button>
          </>
        )}
      </div>
    </>
  );
}

/** Bước xem lại và áp. */
function Review({
  of,
  skin,
  skipped,
  onClose,
  onForget,
  forgetting,
}: {
  of: FaceAt;
  skin: SkinLevel;
  /** Số ảnh chưa nhận diện được nên không có trong kết quả. */
  skipped: number;
  onClose: () => void;
  onForget: () => void;
  forgetting: boolean;
}) {
  const person = usePerson(of, true);
  const apply = useApplyPerson(of, skin);
  const [flipped, setFlipped] = useState<ReadonlySet<string>>(() => new Set());
  const [confirming, setConfirming] = useState(false);
  const found = person.data;
  const { faces, not } = found ? splitFaces(found, flipped) : { faces: [], not: [] };
  const flip = (face: FoundFace) => setFlipped((prev) => toggled(prev, faceKey(face)));
  const total = faces.length + 1;

  return (
    <>
      <div className="-mx-2 mt-3 h-[min(52vh,440px)] overflow-y-auto px-2">
        {person.error ? (
          <Problem>{person.error.message}</Problem>
        ) : !found ? (
          <p
            role="status"
            className="text-neutral-400 opacity-100 transition-opacity delay-200 starting:opacity-0"
          >
            Đang tìm…
          </p>
        ) : (
          <>
            <Section
              title={`Người này, ${count(found.sure.length + 1)} ảnh`}
              hint={
                found.sure.length > 0
                  ? "Ảnh kém chắc nhất đứng đầu. Bấm vào khuôn mặt nhầm để bỏ ra."
                  : "Chưa thấy người này ở ảnh nào khác."
              }
            >
              <FaceTile face={found.face} chosen fixed onFlip={flip} />
              {found.sure.map((f) => (
                <FaceTile
                  key={faceKey(f)}
                  face={f}
                  chosen={!flipped.has(faceKey(f))}
                  onFlip={flip}
                />
              ))}
            </Section>
            {found.maybe.length > 0 ? (
              <Section
                title="Có thể cũng là người này"
                hint="Chưa được chọn. Bấm vào khuôn mặt đúng để thêm."
              >
                {found.maybe.map((f) => (
                  <FaceTile
                    key={faceKey(f)}
                    face={f}
                    chosen={flipped.has(faceKey(f))}
                    onFlip={flip}
                  />
                ))}
              </Section>
            ) : null}
          </>
        )}
      </div>
      {skipped > 0 ? (
        <p className="mt-2 text-[12.5px] text-neutral-400">
          {count(skipped)} ảnh chưa nhận diện nên không có ở đây.
        </p>
      ) : null}
      {apply.error ? <Problem>Chưa áp được: {apply.error.message}</Problem> : null}
      {confirming ? (
        <div className="mt-4 flex items-center gap-2">
          <p className="flex-1 text-[12.5px] leading-5 text-neutral-300">
            Xoá dữ liệu khuôn mặt của dự án? Mức da đã áp vẫn giữ. Lần tìm sau phải nhận diện lại.
          </p>
          <Button variant="ghost" onClick={() => setConfirming(false)}>
            Giữ lại
          </Button>
          <Button variant="danger" disabled={forgetting} onClick={onForget}>
            {forgetting ? "Đang xoá…" : "Xoá"}
          </Button>
        </div>
      ) : (
        <div className="mt-4 flex items-center gap-2">
          <Button
            variant="ghost"
            className="-ml-3 text-neutral-400"
            title="Xoá mọi dữ liệu nhận diện khuôn mặt của dự án này"
            onClick={() => setConfirming(true)}
          >
            Xoá dữ liệu khuôn mặt
          </Button>
          <span className="flex-1" />
          <Button variant="ghost" onClick={onClose}>
            Huỷ
          </Button>
          <Button
            variant="primary"
            disabled={!found || apply.isPending}
            onClick={() => apply.mutate({ faces, not }, { onSuccess: onClose })}
          >
            {apply.isPending
              ? "Đang áp…"
              : `${isOn(skin) ? "Áp cho" : "Tắt chỉnh da ở"} ${count(total)} ảnh`}
          </Button>
        </div>
      )}
    </>
  );
}

/** Một nhóm khuôn mặt có tiêu đề. */
function Section({ title, hint, children }: { title: string; hint: string; children: ReactNode }) {
  return (
    <section className="mb-4">
      <h3 className="font-medium text-neutral-100 tabular-nums">{title}</h3>
      <p className="mb-2 text-[12.5px] leading-5 text-neutral-400">{hint}</p>
      <div className="grid grid-cols-7 gap-1.5">{children}</div>
    </section>
  );
}

/** Một khuôn mặt: sáng và có dấu tích là sẽ áp, tối là không. */
function FaceTile({
  face,
  chosen,
  fixed = false,
  onFlip,
}: {
  face: FoundFace;
  chosen: boolean;
  /** Khuôn mặt đem hỏi: luôn được áp. */
  fixed?: boolean;
  onFlip: (face: FoundFace) => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={chosen}
      disabled={fixed}
      aria-label={`${face.fileName}${fixed ? ", ảnh đang mở" : ""}`}
      title={fixed ? `${face.fileName} (đang mở)` : face.fileName}
      onClick={() => onFlip(face)}
      className={`group/face bg-well relative aspect-square overflow-hidden rounded-md outline-offset-2 ${
        fixed ? "ring-lamp-400 ring-2" : "cursor-pointer"
      }`}
    >
      <img
        src={paAssetUrl("faces", face.chip)}
        alt=""
        loading="lazy"
        draggable={false}
        className={`h-full w-full object-cover transition-[opacity,filter] duration-150 ${
          chosen
            ? ""
            : "opacity-35 grayscale group-hover/face:opacity-70 group-hover/face:grayscale-0"
        }`}
      />
      {fixed ? null : (
        <span
          className={`absolute right-1 bottom-1 flex h-[18px] w-[18px] items-center justify-center rounded-full transition-colors ${
            chosen ? "bg-lamp-400 text-neutral-950" : "border border-white/60 bg-black/40"
          }`}
        >
          {chosen ? <Icon name="check" className="h-3 w-3" /> : null}
        </span>
      )}
    </button>
  );
}

/** Dòng báo lỗi. */
function Problem({ children }: { children: ReactNode }) {
  return (
    <p
      role="alert"
      className="mt-2 text-[12.5px] leading-5 [overflow-wrap:anywhere] text-red-300 select-text"
    >
      {children}
    </p>
  );
}
