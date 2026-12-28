const DB_NAME = 'vanguard-tb-v1';
const STORE_NAME = 'handles';
const DIR_KEY = 'tb-dir';

export interface PermissionHandle extends FileSystemDirectoryHandle {
  queryPermission?: (desc: { mode: 'read' }) => Promise<PermissionState>;
  requestPermission?: (desc: { mode: 'read' }) => Promise<PermissionState>;
  values?: () => AsyncIterable<FileSystemHandle>;
}

export function supportsDirectoryPicker(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof (window as unknown as { showDirectoryPicker?: unknown }).showDirectoryPicker ===
      'function'
  );
}

export async function pickTablebaseDirectory(): Promise<PermissionHandle | null> {
  const picker = (
    window as unknown as {
      showDirectoryPicker?: (opts?: { mode?: 'read' }) => Promise<PermissionHandle>;
    }
  ).showDirectoryPicker;
  if (!picker) {
    return null;
  }
  return picker({ mode: 'read' });
}

function openDb(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === 'undefined') {
    return Promise.resolve(null);
  }
  return new Promise((resolve) => {
    try {
      const req = indexedDB.open(DB_NAME, 1);
      req.onupgradeneeded = () => {
        const db = req.result;
        if (!db.objectStoreNames.contains(STORE_NAME)) {
          db.createObjectStore(STORE_NAME);
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

export async function saveTbDirectoryHandle(handle: PermissionHandle): Promise<void> {
  const db = await openDb();
  if (!db) {
    return;
  }
  await new Promise<void>((resolve) => {
    try {
      const tx = db.transaction(STORE_NAME, 'readwrite');
      tx.objectStore(STORE_NAME).put(handle, DIR_KEY);
      tx.oncomplete = () => resolve();
      tx.onerror = () => resolve();
    } catch {
      resolve();
    } finally {
      db.close();
    }
  });
}

export async function loadTbDirectoryHandle(): Promise<PermissionHandle | null> {
  const db = await openDb();
  if (!db) {
    return null;
  }
  return new Promise((resolve) => {
    try {
      const tx = db.transaction(STORE_NAME, 'readonly');
      const req = tx.objectStore(STORE_NAME).get(DIR_KEY);
      req.onsuccess = () => resolve((req.result as PermissionHandle | undefined) ?? null);
      req.onerror = () => resolve(null);
      tx.oncomplete = () => db.close();
    } catch {
      db.close();
      resolve(null);
    }
  });
}

export async function clearTbDirectoryHandle(): Promise<void> {
  const db = await openDb();
  if (!db) {
    return;
  }
  await new Promise<void>((resolve) => {
    try {
      const tx = db.transaction(STORE_NAME, 'readwrite');
      tx.objectStore(STORE_NAME).delete(DIR_KEY);
      tx.oncomplete = () => resolve();
      tx.onerror = () => resolve();
    } catch {
      resolve();
    } finally {
      db.close();
    }
  });
}

export async function collectTablebaseFilesFromHandle(
  handle: PermissionHandle,
): Promise<File[]> {
  if (!handle.values) {
    return [];
  }
  const files: File[] = [];
  for await (const entry of handle.values()) {
    if (entry.kind !== 'file') {
      continue;
    }
    const lower = entry.name.toLowerCase();
    if (!lower.endsWith('.vtbw') && !lower.endsWith('.vtbd') && !lower.endsWith('.vtbm')) {
      continue;
    }
    const fileHandle = entry as FileSystemFileHandle;
    files.push(await fileHandle.getFile());
  }
  return files;
}
