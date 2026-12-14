import { create } from "zustand";
import { api } from "../lib/api";
import { applyEvent, fromStored, markAnswered, type UiMessage } from "../lib/chat";
import type { ChatEvent, Conversation, ExternalMessage, LlmStatus } from "../lib/types";

export interface ChatProblem {
  kind: "sin_ollama" | "sin_modelo" | "otro";
  message: string;
}

interface ChatState {
  conversations: Conversation[];
  currentId: number | null;
  messages: UiMessage[];
  running: boolean;
  status: LlmStatus | null;
  checking: boolean;
  problem: ChatProblem | null;
  init: () => Promise<void>;
  checkStatus: () => Promise<void>;
  open: (id: number) => Promise<void>;
  startNew: () => void;
  send: (text: string) => Promise<void>;
  stop: () => Promise<void>;
  confirm: (callId: string, approved: boolean) => Promise<void>;
  remove: (id: number) => Promise<void>;
  handle: (event: ChatEvent) => void;
  external: (message: ExternalMessage) => void;
  idle: () => void;
}

function text(err: unknown): string {
  return typeof err === "string" ? err : err instanceof Error ? err.message : "Error desconocido";
}

let listening = false;

export const useChat = create<ChatState>((set, get) => ({
  conversations: [],
  currentId: null,
  messages: [],
  running: false,
  status: null,
  checking: false,
  problem: null,

  init: async () => {
    if (!listening) {
      // Los eventos llegan aunque cambies de sección: se escuchan una sola vez.
      listening = true;
      void api.onChatEvent((event) => get().handle(event));
      void api.onChatIdle(() => get().idle());
      void api.onChatExternal((message) => get().external(message));
    }
    const [conversations, running] = await Promise.all([api.listConversations(), api.chatRunning()]);
    set({ conversations, running });
    void get().checkStatus();
  },

  checkStatus: async () => {
    set({ checking: true });
    try {
      const status = await api.llmStatus();
      set({ status });
      if (status.available && status.model_ready) {
        const problem = get().problem;
        if (problem && problem.kind !== "otro") set({ problem: null });
      }
    } catch (err) {
      set({ problem: { kind: "otro", message: text(err) } });
    } finally {
      set({ checking: false });
    }
  },

  open: async (id) => {
    if (get().running) return;
    const stored = await api.getConversation(id);
    set({ currentId: id, messages: fromStored(stored), problem: null });
    void api.chatView(id);
  },

  startNew: () => {
    if (get().running) return;
    set({ currentId: null, messages: [], problem: null });
    void api.chatView(null);
  },

  send: async (input) => {
    const value = input.trim();
    if (!value || get().running) return;
    const stamp = Date.now();
    set((s) => ({
      running: true,
      problem: null,
      messages: [
        ...s.messages,
        { key: `u${stamp}`, role: "user", text: value, tools: [], streaming: false, stopped: false },
        { key: `a${stamp}`, role: "assistant", text: "", tools: [], streaming: true, stopped: false },
      ],
    }));
    try {
      await api.chatSend(get().currentId, value);
    } catch (err) {
      set((s) => ({
        running: false,
        problem: { kind: "otro", message: text(err) },
        messages: s.messages.slice(0, -1),
      }));
    }
  },

  stop: async () => {
    await api.chatCancel();
  },

  confirm: async (callId, approved) => {
    set((s) => ({ messages: markAnswered(s.messages, callId, approved) }));
    await api.chatConfirm(callId, approved);
  },

  remove: async (id) => {
    await api.deleteConversation(id);
    set((s) => ({
      conversations: s.conversations.filter((c) => c.id !== id),
      ...(s.currentId === id ? { currentId: null, messages: [] } : {}),
    }));
  },

  external: (message) => {
    // Lo que dijiste por voz aparece como si lo hubieras escrito.
    const stamp = Date.now();
    set((s) => ({
      running: true,
      problem: null,
      ...(message.conversation_id !== s.currentId ? { currentId: message.conversation_id } : {}),
      messages: [
        ...(message.conversation_id === s.currentId ? s.messages : []),
        { key: `u${stamp}`, role: "user", text: message.text, tools: [], streaming: false, stopped: false },
        { key: `a${stamp}`, role: "assistant", text: "", tools: [], streaming: true, stopped: false },
      ],
    }));
  },

  handle: (event) => {
    if (event.type === "start") {
      set((s) => ({
        currentId: event.conversation_id,
        conversations: event.title
          ? [
              {
                id: event.conversation_id,
                title: event.title,
                created_at: new Date().toISOString(),
                updated_at: new Date().toISOString(),
              },
              ...s.conversations.filter((c) => c.id !== event.conversation_id),
            ]
          : s.conversations,
      }));
      return;
    }
    if (event.type === "error") {
      set({ problem: { kind: event.kind, message: event.message } });
      if (event.kind !== "otro") void get().checkStatus();
    }
    set((s) => ({ messages: applyEvent(s.messages, event) }));
  },

  idle: () => {
    set((s) => ({
      running: false,
      // Si el turno terminó sin "done" (por ejemplo, un error), no queda nada a medias.
      messages: s.messages.map((m) => (m.streaming ? { ...m, streaming: false } : m)),
    }));
    void api.listConversations().then((conversations) => set({ conversations }));
  },
}));
