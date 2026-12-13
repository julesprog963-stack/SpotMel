export const DEFAULT_CUSTOM_GROUP_ID = "default";

export interface CustomBackgroundGroup {
  id: string;
  name: string;
  createdAt: number;
}

export interface CustomBackgroundItem {
  id: string;
  groupId: string;
  name: string;
  mime: string;
  createdAt: number;
  url: string;
}

interface StoredBackgroundRecord {
  id: string;
  groupId?: string;
  name: string;
  mime: string;
  createdAt: number;
  blob: Blob;
}

const DB_NAME = "spotmel-media";
const DB_VERSION = 2;
const BG_STORE = "backgrounds";
const GROUP_STORE = "groups";
const MAX_DIMENSION = 1440;
const MAX_PASSTHROUGH_BYTES = 6 * 1024 * 1024;
const ALLOWED_EXTENSIONS = /\.(png|jpe?g|webp|gif|bmp|avif)$/i;

function openMediaDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === "undefined") {
      reject(new Error("IndexedDB no disponible"));
      return;
    }
    const req = indexedDB.open(DB_NAME, DB_VERSION);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(BG_STORE)) {
        db.createObjectStore(BG_STORE, { keyPath: "id" });
      }
      if (!db.objectStoreNames.contains(GROUP_STORE)) {
        db.createObjectStore(GROUP_STORE, { keyPath: "id" });
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error ?? new Error("No se pudo abrir IndexedDB"));
  });
}

function cleanDisplayName(filename: string): string {
  const base = filename.replace(/\.[^.]+$/, "").trim();
  if (!base) return "Mi fondo";
  return base.length > 32 ? `${base.slice(0, 29).trim()}...` : base;
}

function isImageFile(file: File): boolean {
  if (file.type.startsWith("image/")) return true;
  return ALLOWED_EXTENSIONS.test(file.name);
}

function readAsImage(blob: Blob): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const objUrl = URL.createObjectURL(blob);
    const img = new Image();
    img.onload = () => {
      URL.revokeObjectURL(objUrl);
      resolve(img);
    };
    img.onerror = () => {
      URL.revokeObjectURL(objUrl);
      reject(new Error("Imagen inválida"));
    };
    img.src = objUrl;
  });
}

function canvasToBlob(canvas: HTMLCanvasElement, mime: string, quality: number): Promise<Blob | null> {
  return new Promise((resolve) => {
    canvas.toBlob((blob) => resolve(blob), mime, quality);
  });
}

async function optimizeImageFile(file: File): Promise<{ blob: Blob; mime: string }> {
  if (file.type === "image/gif" && file.size <= MAX_PASSTHROUGH_BYTES) {
    return { blob: file, mime: "image/gif" };
  }

  const img = await readAsImage(file);
  const srcW = img.naturalWidth || img.width;
  const srcH = img.naturalHeight || img.height;
  if (!srcW || !srcH) {
    throw new Error("Dimensiones de imagen inválidas");
  }

  if (Math.max(srcW, srcH) <= MAX_DIMENSION && file.size <= 450 * 1024 && file.type.startsWith("image/")) {
    return { blob: file, mime: file.type };
  }

  const scale = Math.min(1, MAX_DIMENSION / Math.max(srcW, srcH));
  const outW = Math.max(1, Math.round(srcW * scale));
  const outH = Math.max(1, Math.round(srcH * scale));

  const canvas = document.createElement("canvas");
  canvas.width = outW;
  canvas.height = outH;
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    return { blob: file, mime: file.type || "image/png" };
  }
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, 0, 0, outW, outH);

  const webpBlob = await canvasToBlob(canvas, "image/webp", 0.86);
  if (webpBlob && webpBlob.size > 0) {
    return { blob: webpBlob, mime: "image/webp" };
  }
  const jpgBlob = await canvasToBlob(canvas, "image/jpeg", 0.88);
  if (jpgBlob && jpgBlob.size > 0) {
    return { blob: jpgBlob, mime: "image/jpeg" };
  }
  return { blob: file, mime: file.type || "image/png" };
}

export async function loadCustomBackgroundData(): Promise<{
  groups: CustomBackgroundGroup[];
  items: CustomBackgroundItem[];
}> {
  const db = await openMediaDb();
  try {
    const [groupsRaw, records] = await new Promise<
      [CustomBackgroundGroup[], StoredBackgroundRecord[]]
    >((resolve, reject) => {
      const tx = db.transaction([GROUP_STORE, BG_STORE], "readonly");
      const groupReq = tx.objectStore(GROUP_STORE).getAll();
      const bgReq = tx.objectStore(BG_STORE).getAll();
      let groupsDone: CustomBackgroundGroup[] = [];
      let bgsDone: StoredBackgroundRecord[] = [];
      groupReq.onsuccess = () => {
        groupsDone = (groupReq.result as CustomBackgroundGroup[]) ?? [];
      };
      bgReq.onsuccess = () => {
        bgsDone = (bgReq.result as StoredBackgroundRecord[]) ?? [];
      };
      tx.oncomplete = () => resolve([groupsDone, bgsDone]);
      tx.onerror = () => reject(tx.error ?? new Error("Error leyendo fondos"));
    });

    const groups = groupsRaw
      .filter((g) => g && g.id && g.id !== DEFAULT_CUSTOM_GROUP_ID && g.name)
      .sort((a, b) => a.createdAt - b.createdAt);

    const items = records
      .filter((r) => r && r.id && r.blob)
      .sort((a, b) => b.createdAt - a.createdAt)
      .map((r) => ({
        id: r.id,
        groupId: r.groupId || DEFAULT_CUSTOM_GROUP_ID,
        name: r.name,
        mime: r.mime || r.blob.type || "image/webp",
        createdAt: r.createdAt,
        url: URL.createObjectURL(r.blob),
      }));

    return { groups, items };
  } finally {
    db.close();
  }
}

export async function createCustomBackgroundGroupRecord(
  rawName: string,
): Promise<CustomBackgroundGroup> {
  const name = rawName.trim().slice(0, 28);
  if (!name) {
    throw new Error("Nombre de grupo vacío");
  }
  const now = Date.now();
  const group: CustomBackgroundGroup = {
    id: `grp_${now}_${Math.random().toString(36).slice(2, 6)}`,
    name,
    createdAt: now,
  };
  const db = await openMediaDb();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(GROUP_STORE, "readwrite");
      tx.objectStore(GROUP_STORE).put(group);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error ?? new Error("Error creando grupo"));
    });
    return group;
  } finally {
    db.close();
  }
}

export async function deleteCustomBackgroundGroupRecord(groupId: string): Promise<void> {
  if (!groupId || groupId === DEFAULT_CUSTOM_GROUP_ID) return;
  const db = await openMediaDb();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction([GROUP_STORE, BG_STORE], "readwrite");
      tx.objectStore(GROUP_STORE).delete(groupId);
      const bgStore = tx.objectStore(BG_STORE);
      const req = bgStore.getAll();
      req.onsuccess = () => {
        const all = (req.result as StoredBackgroundRecord[]) ?? [];
        for (const item of all) {
          if (item.groupId === groupId) {
            bgStore.delete(item.id);
          }
        }
      };
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error ?? new Error("Error eliminando grupo"));
    });
  } finally {
    db.close();
  }
}

export async function saveCustomBackgroundFiles(
  files: FileList | File[],
  groupId: string = DEFAULT_CUSTOM_GROUP_ID,
): Promise<CustomBackgroundItem[]> {
  const list = Array.from(files).filter(isImageFile);
  if (list.length === 0) {
    throw new Error("No se seleccionaron imágenes válidas");
  }

  const targetGroupId = groupId || DEFAULT_CUSTOM_GROUP_ID;
  const now = Date.now();
  const prepared: StoredBackgroundRecord[] = [];
  for (let i = 0; i < list.length; i += 1) {
    const file = list[i];
    const { blob, mime } = await optimizeImageFile(file);
    const rand = Math.random().toString(36).slice(2, 7);
    prepared.push({
      id: `bg_${now + i}_${rand}`,
      groupId: targetGroupId,
      name: cleanDisplayName(file.name),
      mime,
      createdAt: now + i,
      blob,
    });
  }

  const db = await openMediaDb();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(BG_STORE, "readwrite");
      const store = tx.objectStore(BG_STORE);
      for (const rec of prepared) {
        store.put(rec);
      }
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error ?? new Error("Error guardando fondo"));
    });
  } finally {
    db.close();
  }

  return prepared
    .sort((a, b) => b.createdAt - a.createdAt)
    .map((r) => ({
      id: r.id,
      groupId: targetGroupId,
      name: r.name,
      mime: r.mime,
      createdAt: r.createdAt,
      url: URL.createObjectURL(r.blob),
    }));
}

export async function deleteCustomBackgroundRecord(id: string): Promise<void> {
  const db = await openMediaDb();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(BG_STORE, "readwrite");
      tx.objectStore(BG_STORE).delete(id);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error ?? new Error("Error eliminando fondo"));
    });
  } finally {
    db.close();
  }
}

export function revokeCustomBackgroundUrl(url: string): void {
  if (url.startsWith("blob:")) {
    try {
      URL.revokeObjectURL(url);
    } catch {
      // ignore
    }
  }
}
