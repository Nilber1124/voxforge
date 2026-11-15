import clsx from "clsx";
import {
  AlertCircle,
  FolderPlus,
  GripVertical,
  Heart,
  Keyboard,
  Loader2,
  Pause,
  Pencil,
  Play,
  Plus,
  Repeat,
  Search,
  Settings2,
  Square,
  SquareStack,
  Star,
  Tags,
  Trash2,
  Upload,
} from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { useMemo, useRef, useState } from "react";
import { ColorPicker, HotkeyRecorder, IconPicker, prettyAccelerator } from "../components/controls";
import { SoundIcon } from "../components/icons";
import { Button, EmptyState, Field, IconButton, Modal, PageHeader, Select, Slider, TextInput, Toggle } from "../components/ui";
import { api } from "../lib/api";
import { duration, pct, SWATCHES } from "../lib/format";
import { useApp } from "../lib/store";
import type { HotkeyBinding, Sound } from "../lib/types";

type View = { kind: "board"; id: number } | { kind: "all" } | { kind: "favorites" };

export default function Soundboard() {
  const sounds = useApp((s) => s.sounds);
  const boards = useApp((s) => s.boards);
  const categories = useApp((s) => s.categories);
  const activeBoardId = useApp((s) => s.activeBoardId);
  const setActiveBoard = useApp((s) => s.setActiveBoard);
  const voices = useApp((s) => s.voices);
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);

  const [view, setView] = useState<View>(activeBoardId ? { kind: "board", id: activeBoardId } : { kind: "all" });
  const [query, setQuery] = useState("");
  const [categoryFilter, setCategoryFilter] = useState<number | "all">("all");
  const [editing, setEditing] = useState<Sound | null>(null);
  const [boardModal, setBoardModal] = useState<{ id: number | null; name: string; icon: string } | null>(null);
  const [catModal, setCatModal] = useState(false);
  const [importing, setImporting] = useState(false);

  const board = view.kind === "board" ? boards.find((b) => b.id === view.id) : undefined;
  const soundById = useMemo(() => new Map(sounds.map((s) => [s.id, s])), [sounds]);

  const visible = useMemo(() => {
    let list: Sound[];
    if (view.kind === "board") list = (board?.soundIds ?? []).map((id) => soundById.get(id)).filter((s): s is Sound => !!s);
    else if (view.kind === "favorites") list = sounds.filter((s) => s.favorite);
    else list = sounds;
    const q = query.trim().toLowerCase();
    if (q) list = list.filter((s) => s.name.toLowerCase().includes(q) || s.originalName.toLowerCase().includes(q));
    if (categoryFilter !== "all") list = list.filter((s) => s.categoryId === categoryFilter);
    return list;
  }, [view, board, soundById, sounds, query, categoryFilter]);

  const canReorder = view.kind === "board" && !query && categoryFilter === "all";
  const playingCount = Object.keys(voices).length;

  const selectView = (v: View) => {
    setView(v);
    if (v.kind === "board") setActiveBoard(v.id);
  };

  const importFiles = async () => {
    const picked = await open({
      multiple: true,
      title: "Importar sonidos",
      filters: [{ name: "Audio", extensions: ["mp3", "wav", "ogg", "oga", "flac"] }],
    });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    if (!paths.length) return;
    setImporting(true);
    const res = await run(
      api.importSounds(paths, view.kind === "board" ? view.id : null, categoryFilter === "all" ? null : categoryFilter),
      "Error al importar",
    );
    setImporting(false);
    if (!res) return;
    useApp.setState((st) => ({ sounds: [...st.sounds, ...res.imported], boards: res.boards }));
    if (res.imported.length)
      toast({ kind: "success", title: `${res.imported.length} sonido${res.imported.length > 1 ? "s" : ""} importado${res.imported.length > 1 ? "s" : ""}` });
    for (const e of res.errors) toast({ kind: "error", title: `No se importó ${e.file}`, message: e.message });
  };

  // Drag & drop reordering inside a board.
  const dragId = useRef<number | null>(null);
  const onDrop = (targetId: number) => {
    const from = dragId.current;
    dragId.current = null;
    if (!board || from === null || from === targetId) return;
    const ids = board.soundIds.filter((id) => id !== from);
    ids.splice(ids.indexOf(targetId), 0, from);
    useApp.setState({ boards: boards.map((b) => (b.id === board.id ? { ...b, soundIds: ids } : b)) });
    void run(api.setBoardSounds(board.id, ids)).then((bs) => bs && useApp.setState({ boards: bs }));
  };

  return (
    <div>
      <PageHeader
        title="Soundboard"
        subtitle="Los sonidos se mezclan con tu voz y se transmiten por el micrófono virtual. Clic para reproducir; clic de nuevo para detener."
        actions={
          <>
            <Button variant="secondary" icon={<Square size={14} />} disabled={!playingCount} onClick={() => run(api.stopAll())}>
              Detener todo{playingCount ? ` (${playingCount})` : ""}
            </Button>
            <Button
              variant="primary"
              icon={importing ? <Loader2 size={15} className="animate-spin" /> : <Upload size={15} />}
              disabled={importing}
              onClick={importFiles}
            >
              Importar sonidos
            </Button>
          </>
        }
      />

      {/* Boards */}
      <div className="mb-4 flex flex-wrap items-center gap-1.5 border-b border-line pb-3">
        <TabButton active={view.kind === "all"} onClick={() => selectView({ kind: "all" })} icon={<SquareStack size={14} />}>
          Biblioteca <span className="text-faint">{sounds.length}</span>
        </TabButton>
        <TabButton active={view.kind === "favorites"} onClick={() => selectView({ kind: "favorites" })} icon={<Star size={14} />}>
          Favoritos
        </TabButton>
        <span className="mx-1 h-5 w-px bg-line-strong" />
        {boards.map((b) => (
          <TabButton
            key={b.id}
            active={view.kind === "board" && view.id === b.id}
            onClick={() => selectView({ kind: "board", id: b.id })}
            onDoubleClick={() => setBoardModal({ id: b.id, name: b.name, icon: b.icon })}
            icon={<SoundIcon name={b.icon} size={14} />}
          >
            {b.name} <span className="text-faint">{b.soundIds.length}</span>
          </TabButton>
        ))}
        <IconButton label="Nuevo tablero" onClick={() => setBoardModal({ id: null, name: "", icon: "layout-grid" })}>
          <Plus size={15} />
        </IconButton>
        {board && (
          <IconButton label="Editar tablero" onClick={() => setBoardModal({ id: board.id, name: board.name, icon: board.icon })}>
            <Pencil size={14} />
          </IconButton>
        )}
      </div>

      {/* Filters */}
      <div className="mb-5 flex flex-wrap items-center gap-3">
        <TextInput label="Buscar sonidos" value={query} onChange={setQuery} placeholder="Buscar…" icon={<Search size={14} />} className="w-64" />
        <div className="flex flex-wrap items-center gap-1.5">
          <Chip active={categoryFilter === "all"} onClick={() => setCategoryFilter("all")}>
            Todas
          </Chip>
          {categories.map((c) => (
            <Chip key={c.id} active={categoryFilter === c.id} onClick={() => setCategoryFilter(c.id)} color={c.color}>
              {c.name}
            </Chip>
          ))}
          <Button size="sm" variant="ghost" icon={<Tags size={13} />} onClick={() => setCatModal(true)}>
            Categorías
          </Button>
        </div>
        {canReorder && visible.length > 1 && (
          <span className="ml-auto flex items-center gap-1 text-[11px] text-faint">
            <GripVertical size={12} /> Arrastra para reordenar
          </span>
        )}
      </div>

      {visible.length === 0 ? (
        <EmptyState
          icon={<SquareStack size={22} />}
          title={sounds.length === 0 ? "Tu biblioteca está vacía" : "No hay sonidos aquí"}
          description={
            sounds.length === 0
              ? "Importa archivos MP3, WAV, OGG o FLAC. Se copian a la biblioteca de VOXFORGE, así que puedes mover o borrar los originales."
              : view.kind === "board"
                ? "Importa sonidos directamente en este tablero o añádelos desde la biblioteca (ajustes del sonido → tableros)."
                : "Prueba con otra búsqueda o categoría."
          }
          action={
            <Button variant="primary" icon={<Upload size={15} />} onClick={importFiles}>
              Importar sonidos
            </Button>
          }
        />
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(178px,1fr))] gap-3">
          {visible.map((s) => (
            <SoundCard
              key={s.id}
              sound={s}
              draggable={canReorder}
              onDragStart={() => (dragId.current = s.id)}
              onDrop={() => onDrop(s.id)}
              onEdit={() => setEditing(s)}
            />
          ))}
        </div>
      )}

      {editing && <SoundSettings sound={soundById.get(editing.id) ?? editing} onClose={() => setEditing(null)} />}
      {boardModal && <BoardModal state={boardModal} onClose={() => setBoardModal(null)} onDeleted={() => selectView({ kind: "all" })} />}
      <CategoriesModal open={catModal} onClose={() => setCatModal(false)} />
    </div>
  );
}

function TabButton({
  active,
  children,
  icon,
  onClick,
  onDoubleClick,
}: {
  active: boolean;
  children: React.ReactNode;
  icon: React.ReactNode;
  onClick: () => void;
  onDoubleClick?: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      onDoubleClick={onDoubleClick}
      className={clsx(
        "flex h-8 items-center gap-2 rounded-lg px-3 text-[13px] font-medium transition-colors",
        active ? "bg-surface-3 text-fg shadow-[inset_0_-2px_0_#8b5cf6]" : "text-muted hover:bg-surface-2 hover:text-fg",
      )}
    >
      {icon}
      {children}
    </button>
  );
}

function Chip({ active, children, onClick, color }: { active: boolean; children: React.ReactNode; onClick: () => void; color?: string }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={clsx(
        "flex h-7 items-center gap-1.5 rounded-full border px-3 text-xs transition-colors",
        active ? "border-violet/50 bg-violet/15 text-fg" : "border-line text-muted hover:border-white/15 hover:text-fg",
      )}
    >
      {color && <span className="size-2 rounded-full" style={{ background: color }} />}
      {children}
    </button>
  );
}

function SoundCard({
  sound,
  draggable,
  onDragStart,
  onDrop,
  onEdit,
}: {
  sound: Sound;
  draggable: boolean;
  onDragStart: () => void;
  onDrop: () => void;
  onEdit: () => void;
}) {
  const voice = useApp((s) => s.voices[sound.id]);
  const error = useApp((s) => s.soundErrors[sound.id]);
  const loading = useApp((s) => s.loadingSounds.has(sound.id));
  const hotkey = useApp((s) => s.hotkeys.find((h) => h.action.type === "playSound" && h.action.soundId === sound.id));
  const run = useApp((s) => s.run);
  const [over, setOver] = useState(false);
  const [pulse, setPulse] = useState(0);

  const state: "idle" | "playing" | "paused" | "error" | "loading" = error
    ? "error"
    : loading
      ? "loading"
      : voice === "playing"
        ? "playing"
        : voice === "paused"
          ? "paused"
          : "idle";

  const trigger = () => {
    if (state === "error" || state === "loading") return;
    setPulse((p) => p + 1); // immediate visual feedback
    void run(api.triggerSound(sound.id), `No se pudo reproducir «${sound.name}»`);
  };

  return (
    <div
      draggable={draggable}
      onDragStart={(e) => {
        e.dataTransfer.effectAllowed = "move";
        onDragStart();
      }}
      onDragOver={(e) => {
        if (!draggable) return;
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setOver(false);
        onDrop();
      }}
      className={clsx(
        "group relative overflow-hidden rounded-[14px] border bg-surface transition-[border-color,box-shadow,transform] duration-150",
        state === "playing" && "border-transparent shadow-[0_0_0_1px_var(--c),0_0_28px_-8px_var(--c)]",
        state === "paused" && "border-warn/40",
        state === "error" && "border-bad/40",
        (state === "idle" || state === "loading") && "border-line hover:border-white/15",
        over && "ring-2 ring-cyan/60",
      )}
      style={{ "--c": sound.color } as React.CSSProperties}
    >
      {/* accent glow */}
      <div
        className="pointer-events-none absolute inset-0 opacity-[0.10] transition-opacity group-hover:opacity-[0.16]"
        style={{ background: `radial-gradient(circle at 20% 0%, ${sound.color}, transparent 65%)` }}
      />
      <button
        key={pulse}
        type="button"
        onClick={trigger}
        aria-label={`${state === "playing" ? "Detener" : "Reproducir"} ${sound.name}`}
        className={clsx("relative block w-full px-4 pt-4 pb-3 text-left", pulse > 0 && "animate-pop")}
      >
        <div className="flex items-start justify-between">
          <span
            className="grid size-10 place-items-center rounded-xl"
            style={{ background: `${sound.color}24`, color: sound.color }}
          >
            {state === "loading" ? (
              <Loader2 size={18} className="animate-spin" />
            ) : state === "error" ? (
              <AlertCircle size={18} className="text-bad" />
            ) : (
              <SoundIcon name={sound.icon} size={19} />
            )}
          </span>
          <span className="flex items-center gap-1 text-faint">
            {sound.looped && <Repeat size={12} />}
            {sound.favorite && <Heart size={12} className="fill-current text-pink-400" />}
          </span>
        </div>
        <div className="mt-3 truncate text-[13px] font-semibold" title={sound.name}>
          {sound.name}
        </div>
        <div className="mt-0.5 flex items-center gap-2 text-[11px] text-muted">
          {state === "playing" ? (
            <span className="flex items-center gap-1.5 font-medium" style={{ color: sound.color }}>
              <EqBars /> Reproduciendo
            </span>
          ) : state === "paused" ? (
            <span className="text-warn">En pausa</span>
          ) : state === "error" ? (
            <span className="truncate text-bad" title={error}>
              Error de archivo
            </span>
          ) : state === "loading" ? (
            "Cargando…"
          ) : (
            duration(sound.durationMs)
          )}
        </div>
      </button>
      <div className="relative flex items-center gap-1 border-t border-line px-2 py-1.5">
        {hotkey ? (
          <span className="flex items-center gap-1 truncate rounded px-1.5 font-mono text-[10px] text-muted" title="Atajo global">
            <Keyboard size={11} /> {prettyAccelerator(hotkey.accelerator)}
          </span>
        ) : (
          <span className="px-1.5 text-[10px] text-faint">{pct(sound.volume)}</span>
        )}
        <div className="ml-auto flex items-center">
          {(state === "playing" || state === "paused") && (
            <>
              <IconButton label={state === "paused" ? "Reanudar" : "Pausar"} onClick={() => run(api.pauseSound(sound.id))} className="size-7">
                {state === "paused" ? <Play size={13} /> : <Pause size={13} />}
              </IconButton>
              <IconButton label="Detener" onClick={() => run(api.stopSound(sound.id))} className="size-7">
                <Square size={12} />
              </IconButton>
            </>
          )}
          <IconButton label="Ajustes del sonido" onClick={onEdit} className="size-7">
            <Settings2 size={13} />
          </IconButton>
        </div>
      </div>
      {draggable && <GripVertical size={12} className="absolute top-2 left-1 text-faint opacity-0 group-hover:opacity-100" />}
    </div>
  );
}

function EqBars() {
  return (
    <span className="flex h-2.5 items-end gap-[2px]">
      {[0, 1, 2].map((i) => (
        <span
          key={i}
          className="w-[2px] rounded-full bg-current"
          style={{ height: "100%", animation: `vf-eq 0.${7 + i}s ease-in-out ${i * 0.12}s infinite alternate` }}
        />
      ))}
    </span>
  );
}

function SoundSettings({ sound, onClose }: { sound: Sound; onClose: () => void }) {
  const categories = useApp((s) => s.categories);
  const boards = useApp((s) => s.boards);
  const hotkeys = useApp((s) => s.hotkeys);
  const run = useApp((s) => s.run);
  const upsert = useApp((s) => s.upsertSound);
  const toast = useApp((s) => s.toast);
  const [name, setName] = useState(sound.name);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const binding = hotkeys.find((h) => h.action.type === "playSound" && h.action.soundId === sound.id);
  const [conflict, setConflict] = useState<string | null>(null);

  const patch = async (p: Parameters<typeof api.updateSound>[1]) => {
    const s = await run(api.updateSound(sound.id, p));
    if (s) upsert(s);
  };

  const setHotkey = async (acc: string | null) => {
    setConflict(null);
    let next: HotkeyBinding[] = hotkeys.filter((h) => h !== binding);
    if (acc) {
      const normalized = await run(api.validateAccelerator(acc), "Atajo no válido");
      if (!normalized) return;
      const clash = next.find((h) => h.accelerator.toUpperCase() === normalized.toUpperCase());
      if (clash) {
        setConflict(`${prettyAccelerator(normalized)} ya está asignado a otra acción. Elige otra combinación.`);
        return;
      }
      next = [...next, { id: binding?.id ?? crypto.randomUUID(), accelerator: normalized, action: { type: "playSound", soundId: sound.id } }];
    }
    const saved = await run(api.setHotkeys(next), "No se pudo guardar el atajo");
    if (saved) {
      useApp.getState().setHotkeys(saved);
      if (acc) toast({ kind: "info", title: "Atajo enviado al escritorio", message: "Tu escritorio puede pedirte que confirmes los atajos globales." });
    }
  };

  const toggleBoard = async (boardId: number, member: boolean) => {
    const res = member ? await run(api.removeSoundFromBoard(boardId, sound.id)) : await run(api.addSoundsToBoard(boardId, [sound.id]));
    if (res) useApp.setState({ boards: res });
  };

  const remove = async () => {
    const ok = await run(api.deleteSound(sound.id).then(() => true), "No se pudo eliminar el sonido");
    if (!ok) return;
    useApp.setState((st) => ({
      sounds: st.sounds.filter((s) => s.id !== sound.id),
      boards: st.boards.map((b) => ({ ...b, soundIds: b.soundIds.filter((id) => id !== sound.id) })),
      hotkeys: st.hotkeys.filter((h) => !(h.action.type === "playSound" && h.action.soundId === sound.id)),
    }));
    onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title="Ajustes del sonido"
      width="max-w-2xl"
      footer={
        <>
          {confirmDelete ? (
            <>
              <span className="mr-auto self-center text-xs text-bad">¿Eliminar definitivamente? Se borrará el archivo de la biblioteca.</span>
              <Button variant="ghost" onClick={() => setConfirmDelete(false)}>
                Cancelar
              </Button>
              <Button variant="danger" icon={<Trash2 size={14} />} onClick={remove}>
                Eliminar
              </Button>
            </>
          ) : (
            <>
              <Button variant="danger" className="mr-auto" icon={<Trash2 size={14} />} onClick={() => setConfirmDelete(true)}>
                Eliminar sonido
              </Button>
              <Button variant="primary" onClick={onClose}>
                Listo
              </Button>
            </>
          )}
        </>
      }
    >
      <div className="grid gap-5 md:grid-cols-2">
        <div className="space-y-4">
          <Field label="Nombre" hint={`Archivo original: ${sound.originalName}`}>
            <TextInput label="Nombre del sonido" value={name} onChange={setName} onEnter={() => patch({ name })} />
            {name !== sound.name && (
              <Button size="sm" variant="secondary" className="mt-2" onClick={() => patch({ name })}>
                Guardar nombre
              </Button>
            )}
          </Field>
          <Slider
            label="Volumen individual"
            value={sound.volume}
            min={0}
            max={1.5}
            step={0.01}
            format={pct}
            onChange={(v) => {
              upsert({ ...sound, volume: v });
              void api.updateSound(sound.id, { volume: v });
            }}
            help="Se aplica antes del fader Soundboard del mixer. Los cambios se oyen al instante, incluso mientras suena."
          />
          <div className="flex items-center justify-between">
            <span className="text-[13px]">Reproducir en bucle</span>
            <Toggle label="Bucle" checked={sound.looped} onChange={(v) => patch({ looped: v })} />
          </div>
          <div className="flex items-center justify-between">
            <span className="text-[13px]">Favorito</span>
            <Toggle label="Favorito" checked={sound.favorite} onChange={(v) => patch({ favorite: v })} />
          </div>
          <Field label="Categoría">
            <Select
              label="Categoría"
              value={String(sound.categoryId ?? "")}
              onChange={(v) => patch({ categoryId: v ? Number(v) : null })}
              options={[{ value: "", label: "Sin categoría" }, ...categories.map((c) => ({ value: String(c.id), label: c.name }))]}
            />
          </Field>
          <Field label="Atajo global" hint="Funciona con VOXFORGE minimizado o en segundo plano. Reproduce o detiene el sonido.">
            <HotkeyRecorder value={binding?.accelerator ?? null} onChange={setHotkey} conflict={conflict} />
          </Field>
        </div>
        <div className="space-y-4">
          <Field label="Icono">
            <IconPicker value={sound.icon} onChange={(icon) => patch({ icon })} />
          </Field>
          <Field label="Color">
            <ColorPicker value={sound.color} onChange={(color) => patch({ color })} />
          </Field>
          <Field label="Tableros">
            <div className="space-y-1.5">
              {boards.map((b) => {
                const member = b.soundIds.includes(sound.id);
                return (
                  <label key={b.id} className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-line px-3 py-2 hover:bg-surface-2">
                    <input type="checkbox" checked={member} onChange={() => toggleBoard(b.id, member)} className="accent-violet-500" />
                    <SoundIcon name={b.icon} size={14} className="text-muted" />
                    <span className="text-[13px]">{b.name}</span>
                  </label>
                );
              })}
            </div>
          </Field>
        </div>
      </div>
    </Modal>
  );
}

function BoardModal({
  state,
  onClose,
  onDeleted,
}: {
  state: { id: number | null; name: string; icon: string };
  onClose: () => void;
  onDeleted: () => void;
}) {
  const run = useApp((s) => s.run);
  const boards = useApp((s) => s.boards);
  const [name, setName] = useState(state.name);
  const [icon, setIcon] = useState(state.icon);

  const save = async () => {
    if (state.id === null) {
      const b = await run(api.createBoard(name, icon));
      if (b) {
        useApp.setState({ boards: [...boards, b] });
        onClose();
      }
    } else {
      const ok = await run(api.updateBoard(state.id, name, icon).then(() => true));
      if (ok) {
        useApp.setState({ boards: boards.map((b) => (b.id === state.id ? { ...b, name: name.trim(), icon } : b)) });
        onClose();
      }
    }
  };
  const remove = async () => {
    if (state.id === null) return;
    const res = await run(api.deleteBoard(state.id));
    if (res) {
      useApp.setState({ boards: res });
      onDeleted();
      onClose();
    }
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={state.id === null ? "Nuevo tablero" : "Editar tablero"}
      footer={
        <>
          {state.id !== null && (
            <Button variant="danger" className="mr-auto" icon={<Trash2 size={14} />} onClick={remove}>
              Eliminar tablero
            </Button>
          )}
          <Button variant="ghost" onClick={onClose}>
            Cancelar
          </Button>
          <Button variant="primary" onClick={save} disabled={!name.trim()}>
            Guardar
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        <Field label="Nombre" hint="Eliminar un tablero no borra sus sonidos de la biblioteca.">
          <TextInput label="Nombre del tablero" value={name} onChange={setName} autoFocus onEnter={save} placeholder="p. ej. Partidas" />
        </Field>
        <Field label="Icono">
          <IconPicker value={icon} onChange={setIcon} />
        </Field>
      </div>
    </Modal>
  );
}

function CategoriesModal({ open, onClose }: { open: boolean; onClose: () => void }) {
  const categories = useApp((s) => s.categories);
  const run = useApp((s) => s.run);
  const [name, setName] = useState("");
  const [color, setColor] = useState(SWATCHES[0]!);

  const add = async () => {
    const c = await run(api.createCategory(name, color));
    if (c) {
      useApp.setState({ categories: [...categories, c] });
      setName("");
    }
  };
  const remove = async (id: number) => {
    const ok = await run(api.deleteCategory(id).then(() => true));
    if (ok)
      useApp.setState((st) => ({
        categories: st.categories.filter((c) => c.id !== id),
        sounds: st.sounds.map((s) => (s.categoryId === id ? { ...s, categoryId: null } : s)),
      }));
  };

  return (
    <Modal open={open} onClose={onClose} title="Categorías">
      <div className="space-y-4">
        <div className="space-y-1.5">
          {categories.length === 0 && <p className="text-xs text-muted">Aún no hay categorías.</p>}
          {categories.map((c) => (
            <div key={c.id} className="flex items-center gap-3 rounded-lg border border-line px-3 py-2">
              <span className="size-3 rounded-full" style={{ background: c.color }} />
              <span className="flex-1 text-[13px]">{c.name}</span>
              <IconButton label={`Eliminar ${c.name}`} onClick={() => remove(c.id)}>
                <Trash2 size={14} />
              </IconButton>
            </div>
          ))}
        </div>
        <div className="space-y-3 rounded-xl border border-line p-3">
          <TextInput label="Nueva categoría" value={name} onChange={setName} placeholder="Nombre de la categoría" onEnter={add} />
          <ColorPicker value={color} onChange={setColor} />
          <Button variant="primary" icon={<FolderPlus size={14} />} disabled={!name.trim()} onClick={add}>
            Crear categoría
          </Button>
        </div>
      </div>
    </Modal>
  );
}

