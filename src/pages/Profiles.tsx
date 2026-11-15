import clsx from "clsx";
import { Check, Copy, Keyboard, Mic, Pencil, Plus, Star, Trash2 } from "lucide-react";
import { useState } from "react";
import { IconPicker } from "../components/controls";
import { SoundIcon } from "../components/icons";
import { Badge, Button, Field, IconButton, Modal, PageHeader, TextInput, Toggle } from "../components/ui";
import { api } from "../lib/api";
import { deviceLabel } from "../lib/format";
import { useApp } from "../lib/store";
import type { Profile } from "../lib/types";

export default function Profiles() {
  const profiles = useApp((s) => s.profiles);
  const activeId = useApp((s) => s.activeProfileId);
  const devices = useApp((s) => s.devices);
  const boards = useApp((s) => s.boards);
  const liveConfig = useApp((s) => s.config);
  const liveHotkeys = useApp((s) => s.hotkeys);
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const [edit, setEdit] = useState<{ id: number | null; name: string; icon: string; copyFrom: number | null } | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<Profile | null>(null);

  const refresh = async () => {
    const list = await run(api.listProfiles());
    if (list) useApp.setState({ profiles: list });
  };

  const activate = async (p: Profile) => {
    const res = await run(api.activateProfile(p.id), "No se pudo cambiar de perfil");
    if (res) {
      toast({ kind: "success", title: `Perfil «${res.name}» activo` });
      await refresh();
    }
  };

  const save = async () => {
    if (!edit) return;
    if (edit.id === null) {
      const p = await run(api.createProfile(edit.name, edit.icon, edit.copyFrom));
      if (p) toast({ kind: "success", title: `Perfil «${p.name}» creado` });
    } else {
      await run(api.renameProfile(edit.id, edit.name, edit.icon));
    }
    setEdit(null);
    await refresh();
  };

  return (
    <div>
      <PageHeader
        title="Profiles"
        subtitle="Cada perfil guarda micrófono, procesamiento, volúmenes del mixer, monitorización, tablero activo y atajos. Los cambios se guardan automáticamente en el perfil activo."
        actions={
          <Button variant="primary" icon={<Plus size={15} />} onClick={() => setEdit({ id: null, name: "", icon: "sparkles", copyFrom: activeId })}>
            Nuevo perfil
          </Button>
        }
      />

      <div className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-4">
        {profiles.map((p) => {
          const active = p.id === activeId;
          // The active profile's live state is newer than the stored copy.
          const engine = active && liveConfig ? liveConfig : p.data.engine;
          const hotkeys = active ? liveHotkeys : p.data.hotkeys;
          const board = boards.find((b) => b.id === p.data.boardId);
          return (
            <div
              key={p.id}
              className={clsx(
                "vf-card relative flex flex-col p-5 transition-[border-color,box-shadow]",
                active && "border-violet/40 shadow-glow",
              )}
            >
              <div className="flex items-start gap-3">
                <span className={clsx("grid size-11 place-items-center rounded-xl", active ? "bg-violet/15 text-violet-soft" : "bg-surface-3 text-muted")}>
                  <SoundIcon name={p.icon} size={20} />
                </span>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[15px] font-semibold">{p.name}</div>
                  <div className="mt-1 flex flex-wrap gap-1.5">
                    {active && <Badge tone="violet">Activo</Badge>}
                    {p.isDefault && <Badge tone="neutral">Predeterminado</Badge>}
                  </div>
                </div>
              </div>

              <dl className="mt-4 space-y-1.5 text-xs">
                <Row icon={<Mic size={12} />} label="Micrófono" value={deviceLabel(devices, engine.inputDevice)} />
                <Row
                  label="Procesado"
                  value={[engine.denoise.enabled && "Ruido", engine.gate.enabled && "Gate", engine.compressor.enabled && "Compresor"].filter(Boolean).join(" · ") || "Ninguno"}
                />
                <Row label="Mezcla" value={`Mic ${Math.round(engine.mixer.mic.volume * 100)} % · SB ${Math.round(engine.mixer.soundboard.volume * 100)} %`} />
                <Row label="Tablero" value={board?.name ?? "—"} />
                <Row icon={<Keyboard size={12} />} label="Atajos" value={String(hotkeys.length)} />
              </dl>

              <div className="mt-5 flex items-center gap-1.5 border-t border-line pt-4">
                {active ? (
                  <Button size="sm" variant="secondary" disabled icon={<Check size={13} />}>
                    En uso
                  </Button>
                ) : (
                  <Button size="sm" variant="primary" onClick={() => activate(p)}>
                    Activar
                  </Button>
                )}
                <div className="ml-auto flex">
                  <IconButton label="Establecer como predeterminado" active={p.isDefault} onClick={() => run(api.setDefaultProfile(p.id)).then(refresh)}>
                    <Star size={14} className={p.isDefault ? "fill-current" : ""} />
                  </IconButton>
                  <IconButton label="Duplicar" onClick={() => setEdit({ id: null, name: `${p.name} (copia)`, icon: p.icon, copyFrom: p.id })}>
                    <Copy size={14} />
                  </IconButton>
                  <IconButton label="Editar nombre e icono" onClick={() => setEdit({ id: p.id, name: p.name, icon: p.icon, copyFrom: null })}>
                    <Pencil size={14} />
                  </IconButton>
                  <IconButton label="Eliminar" disabled={profiles.length <= 1} onClick={() => setConfirmDelete(p)}>
                    <Trash2 size={14} />
                  </IconButton>
                </div>
              </div>
            </div>
          );
        })}
      </div>

      {edit && (
        <Modal
          open
          onClose={() => setEdit(null)}
          title={edit.id === null ? (edit.copyFrom ? "Nuevo perfil" : "Nuevo perfil vacío") : "Editar perfil"}
          footer={
            <>
              <Button variant="ghost" onClick={() => setEdit(null)}>
                Cancelar
              </Button>
              <Button variant="primary" disabled={!edit.name.trim()} onClick={save}>
                Guardar
              </Button>
            </>
          }
        >
          <div className="space-y-4">
            <Field label="Nombre">
              <TextInput label="Nombre del perfil" value={edit.name} autoFocus onChange={(name) => setEdit({ ...edit, name })} onEnter={save} placeholder="p. ej. Torneo" />
            </Field>
            {edit.id === null && (
              <div className="flex items-center justify-between rounded-lg border border-line px-3 py-2.5">
                <div>
                  <div className="text-[13px]">Copiar configuración</div>
                  <div className="text-[11px] text-muted">
                    {edit.copyFrom ? `Desde «${profiles.find((x) => x.id === edit.copyFrom)?.name}»` : "Empezar con valores por defecto"}
                  </div>
                </div>
                <Toggle label="Copiar configuración" checked={edit.copyFrom !== null} onChange={(v) => setEdit({ ...edit, copyFrom: v ? activeId : null })} />
              </div>
            )}
            <Field label="Icono">
              <IconPicker value={edit.icon} onChange={(icon) => setEdit({ ...edit, icon })} />
            </Field>
          </div>
        </Modal>
      )}

      {confirmDelete && (
        <Modal
          open
          onClose={() => setConfirmDelete(null)}
          title="Eliminar perfil"
          footer={
            <>
              <Button variant="ghost" onClick={() => setConfirmDelete(null)}>
                Cancelar
              </Button>
              <Button
                variant="danger"
                icon={<Trash2 size={14} />}
                onClick={async () => {
                  await run(api.deleteProfile(confirmDelete.id));
                  setConfirmDelete(null);
                  await refresh();
                }}
              >
                Eliminar
              </Button>
            </>
          }
        >
          <p className="text-sm text-muted">
            Se eliminará «{confirmDelete.name}» y sus atajos. Los sonidos no se borran.
            {confirmDelete.id === activeId && " Al ser el perfil activo, VOXFORGE cambiará al perfil predeterminado."}
          </p>
        </Modal>
      )}
    </div>
  );
}

function Row({ icon, label, value }: { icon?: React.ReactNode; label: string; value: string }) {
  return (
    <div className="flex items-center gap-2">
      <dt className="flex w-24 shrink-0 items-center gap-1.5 text-faint">
        {icon}
        {label}
      </dt>
      <dd className="truncate text-muted" title={value}>
        {value}
      </dd>
    </div>
  );
}
