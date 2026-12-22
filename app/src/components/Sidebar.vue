<script setup lang="ts">
// 设置不是一页，是盖在首屏上的窗口（DESIGN §15）——
// 所以 active 传的是「当前页」，设置打开时传 settings 只是为了高亮这一项。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, onChange } from "../lib/ipc";
import { memoryPanel, openChanges, openExtensions, openMemory, openSkills, openTasks } from "../lib/bus";
import { t } from "../lib/i18n";

defineProps<{ active: string }>();
const emit = defineEmits<{ go: [key: any] }>();

const items = computed(() => [
  { key: "home", label: t("nav.home"), hint: "1" },
  { key: "notes", label: t("nav.notes"), hint: "2" },
  { key: "todos", label: t("nav.todos"), hint: "3" },
  { key: "apps", label: t("nav.apps"), hint: "4" },
  { key: "clips", label: t("nav.clips"), hint: "5" },
  { key: "calendar", label: t("nav.calendar"), hint: "6" },
  { key: "focus", label: t("nav.focus"), hint: "7" },
  { key: "settings", label: t("nav.settings"), hint: "8" },
]);

const collapsed = ref(false);

/** 变更：不是一页，是覆盖层（DESIGN §16.2 放在左侧导航里，
 *  因为「它改过我什么」是一个随时要能查的状态，不是一个目的地）。
 *  角标数字是「还站着、能撤销」的处数——回滚完就归零，不用手动刷。 */
const pending = ref(0);
/** 记忆：同「变更」一样是覆盖层。角标只数候选——核心层是常态，
 *  数它会变成一个永远不归零的数字，反而没人看。 */
const cand = ref(0);
async function readCand(): Promise<void> {
  try {
    const all = await invoke<{ layer: string }[]>("memory_list");
    cand.value = all.filter((m) => m.layer === "cand").length;
  } catch {
    cand.value = 0;
  }
}
async function readPending(): Promise<void> {
  try {
    pending.value = await invoke<number>("change_pending");
  } catch {
    pending.value = 0;
  }
}
let off: (() => void) | null = null;
onMounted(async () => {
  await readPending();
  await readCand();
  off = await onChange("agent", () => {
    void readPending();
    void readCand();
  });
});
onUnmounted(() => off?.());

/** 记忆面板关掉之后重数一次候选：在面板里转正/忽略之后，
 *  侧栏那个数字必须跟着变，否则人会以为没生效（DESIGN §17.2 的角标语义）。 */
watch(memoryPanel, (open) => {
  if (!open) void readCand();
});
</script>

<template>
  <nav class="side" :class="{ collapsed }">
    <button class="toggle" :title="collapsed ? t('nav.expand') : t('nav.collapse')" @click="collapsed = !collapsed">
      {{ collapsed ? "»" : "«" }}
    </button>
    <ul>
      <li v-for="it in items" :key="it.key">
        <button :class="{ on: active === it.key }" @click="emit('go', it.key)">
          <span class="lab">{{ it.label }}</span>
          <span class="hint">{{ it.hint }}</span>
        </button>
      </li>
      <li>
        <button :class="{ on: false }" @click="openChanges()">
          <span class="lab">{{ t("nav.changes") }}</span>
          <span v-if="pending" class="num">{{ pending }}</span>
          <span v-else class="hint">⌃⇧H</span>
        </button>
      </li>
      <li>
        <button :class="{ on: false }" @click="openMemory(cand ? 'cand' : 'core')">
          <span class="lab">{{ t("nav.memory") }}</span>
          <span v-if="cand" class="num">{{ cand }}</span>
          <span v-else class="hint">⌃⇧M</span>
        </button>
      </li>
      <li>
        <button :class="{ on: false }" @click="openSkills()">
          <span class="lab">{{ t("nav.skills") }}</span>
          <span class="hint">⌃⇧S</span>
        </button>
      </li>
      <li>
        <button :class="{ on: false }" @click="openExtensions()">
          <span class="lab">{{ t("nav.extensions") }}</span>
          <span class="hint">⌃⇧E</span>
        </button>
      </li>
      <li>
        <button :class="{ on: false }" @click="openTasks()">
          <span class="lab">{{ t("nav.tasks") }}</span>
          <span class="hint">⌃⇧G</span>
        </button>
      </li>
    </ul>
    <div class="foot">
      <span class="kb">Ctrl</span><span class="kb">K</span>
      <span class="kbt">{{ t("nav.palette") }}</span>
    </div>
  </nav>
</template>

<style scoped>
.side {
  width: 176px;
  flex: none;
  display: flex;
  flex-direction: column;
  padding: 12px 10px;
  border-right: 1px solid var(--line);
  transition: width 200ms ease;
}
.side.collapsed {
  width: 64px;
}
.toggle {
  align-self: flex-end;
  width: 24px;
  height: 24px;
  border-radius: 7px;
  color: var(--faint);
  margin-bottom: 10px;
}
.toggle:hover {
  color: var(--text);
  background: var(--panel);
}
ul {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
li button {
  width: 100%;
  height: 34px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 10px;
  border-radius: 9px;
  color: var(--muted);
  transition: background 140ms, color 140ms;
}
li button:hover {
  background: var(--panel);
  color: var(--text);
}
li button.on {
  background: var(--lime-dim);
  color: var(--accent-fg);
}
.lab {
  font-size: 12.5px;
}
.collapsed .lab {
  display: none;
}
.num {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.1);
  border: 1px solid rgb(var(--lime-rgb) / 0.22);
  border-radius: 4px;
  padding: 0 4px;
  line-height: 14px;
}
.collapsed .num {
  margin-left: 0;
}
.hint {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
  opacity: 0.7;
}
.collapsed .hint {
  display: none;
}
.foot {
  margin-top: auto;
  display: flex;
  align-items: center;
  gap: 3px;
  padding: 0 4px;
  color: var(--faint);
}
.kb {
  font-family: var(--mono);
  font-size: 9px;
  padding: 2px 5px;
  border: 1px solid var(--line-2);
  border-radius: 5px;
}
.kbt {
  font-size: 10px;
  margin-left: 2px;
}
.collapsed .kbt {
  display: none;
}
</style>
