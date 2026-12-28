import {
  useEffect,
  useRef,
  useState,
  type ChangeEvent,
  type CSSProperties,
  type DragEvent,
  type FormEvent,
} from "react";
import { Check, FolderPlus, ImagePlus, PlayCircle, Shuffle, Trash2, X } from "lucide-react";
import { getSceneGroups } from "../../i18n";
import {
  useSpotMelStore,
  useT,
  type PixelSceneId,
  type PixelSceneThemeId,
} from "../../store/useSpotMelStore";
import { DEFAULT_CUSTOM_GROUP_ID } from "../../utils/customBackgrounds";
import { PixelArtBackdrop } from "./PixelArtBackdrop";
import { triggerHaptic } from "./HardwareButton";

const SLIDE_INTERVAL_OPTIONS = [8, 12, 20, 30] as const;

export function SceneDrawer() {
  const { t, language } = useT();
  const sceneGroups = getSceneGroups(language);
  const {
    sceneDrawerOpen,
    setSceneDrawerOpen,
    pixelScene,
    setPixelScene,
    sceneTheme,
    setSceneTheme,
    sceneOpacity,
    setSceneOpacity,
    customGroups,
    customBackgrounds,
    activeCustomGroupId,
    setActiveCustomGroupId,
    customSlideIntervalSec,
    setCustomSlideIntervalSec,
    createCustomGroup,
    deleteCustomGroup,
    uploadCustomBackgrounds,
    removeCustomBackground,
    showToast,
  } = useSpotMelStore();

  const [activeTab, setActiveTab] = useState<PixelSceneThemeId>(sceneTheme);
  const [uploading, setUploading] = useState(false);
  const [draggingOver, setDraggingOver] = useState(false);
  const [newGroupOpen, setNewGroupOpen] = useState(false);
  const [newGroupName, setNewGroupName] = useState("");
  const fileInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (sceneDrawerOpen) {
      setActiveTab(sceneTheme);
      setNewGroupOpen(false);
    }
  }, [sceneDrawerOpen, sceneTheme]);

  if (!sceneDrawerOpen) return null;

  const isCustomTab = activeTab === "custom";
  const group = sceneGroups.find((g) => g.id === activeTab) ?? sceneGroups[0];
  const heading = isCustomTab ? t("scene.customHeading") : group.heading;

  const selectedCustomGroupName =
    activeCustomGroupId === DEFAULT_CUSTOM_GROUP_ID
      ? t("scene.defaultGroup")
      : (customGroups.find((g) => g.id === activeCustomGroupId)?.name ?? t("scene.defaultGroup"));
  const groupBackgrounds = customBackgrounds.filter(
    (b) => b.groupId === activeCustomGroupId,
  );
  const isGroupPerScreenActive =
    pixelScene === `custom-screen:${activeCustomGroupId}` ||
    (pixelScene === "auto" && sceneTheme === "custom");
  const isGroupSlideActive = pixelScene === `custom-slide:${activeCustomGroupId}`;

  const pickScene = (id: PixelSceneId, label: string, themeId: PixelSceneThemeId) => {
    triggerHaptic(10);
    setSceneTheme(themeId);
    setPixelScene(id);
    const groupLabel = themeId === "custom" ? selectedCustomGroupName : group.label;
    showToast(t("scene.toast", { group: groupLabel, label }));
  };

  const processFiles = async (files: FileList | File[] | null) => {
    if (!files || files.length === 0 || uploading) return;
    setUploading(true);
    try {
      const count = await uploadCustomBackgrounds(files, activeCustomGroupId);
      triggerHaptic(12);
      setActiveTab("custom");
      showToast(t("scene.uploadSuccess", { count }));
    } catch (err) {
      const msg = err instanceof Error && err.message.trim() ? err.message : "";
      showToast(msg && /20 MB|tiempo agotado|bloqueado|espacio|leer|decodificar/i.test(msg) ? msg : t("scene.uploadError"));
    } finally {
      setUploading(false);
    }
  };

  const handleFileChange = (e: ChangeEvent<HTMLInputElement>) => {
    const files = e.currentTarget.files ? Array.from(e.currentTarget.files) : [];
    e.currentTarget.value = "";
    void processFiles(files);
  };

  const handleDrop = (e: DragEvent<HTMLButtonElement>) => {
    e.preventDefault();
    setDraggingOver(false);
    void processFiles(e.dataTransfer.files);
  };

  const handleCreateGroup = async (e: FormEvent) => {
    e.preventDefault();
    const clean = newGroupName.trim();
    if (!clean) return;
    try {
      const created = await createCustomGroup(clean);
      triggerHaptic(10);
      setNewGroupName("");
      setNewGroupOpen(false);
      showToast(t("scene.groupCreated", { name: created.name }));
    } catch {
      // ignore empty name
    }
  };

  const allGroups = [
    { id: DEFAULT_CUSTOM_GROUP_ID, name: t("scene.defaultGroup"), isDefault: true },
    ...customGroups.map((g) => ({ id: g.id, name: g.name, isDefault: false })),
  ];

  return (
    <div
      className="scene-drawer-backdrop"
      role="presentation"
      onClick={() => setSceneDrawerOpen(false)}
    >
      <div
        className="scene-drawer"
        role="dialog"
        aria-label={t("scene.drawerAria")}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="scene-drawer-head">
          <div>
            <span className="hw-engraved-label">{t("scene.eyebrow")}</span>
            <h3>{heading}</h3>
          </div>
          <button
            type="button"
            className="icon-btn"
            aria-label={t("scene.closeAria")}
            onClick={() => setSceneDrawerOpen(false)}
          >
            <X size={18} />
          </button>
        </div>

        <div className="scene-theme-tabs" role="tablist" aria-label={t("scene.tabsAria")}>
          {sceneGroups.map((g) => (
            <button
              key={g.id}
              type="button"
              role="tab"
              aria-selected={activeTab === g.id}
              className="scene-theme-tab"
              onClick={() => {
                triggerHaptic(6);
                setActiveTab(g.id);
                if (pixelScene === "auto") {
                  setSceneTheme(g.id);
                }
              }}
            >
              {g.label}
            </button>
          ))}
          <button
            key="custom"
            type="button"
            role="tab"
            aria-selected={isCustomTab}
            className="scene-theme-tab scene-theme-tab-wide"
            onClick={() => {
              triggerHaptic(6);
              setActiveTab("custom");
              if (pixelScene === "auto" && customBackgrounds.length > 0) {
                setSceneTheme("custom");
              }
            }}
          >
            <ImagePlus size={14} />
            <span>
              {t("scene.customTab")}
              {customBackgrounds.length > 0 ? ` (${customBackgrounds.length})` : ""}
            </span>
          </button>
        </div>

        {isCustomTab ? (
          <>
            <div className="scene-group-bar">
              <div className="scene-group-chips" role="tablist" aria-label={t("scene.customHeading")}>
                {allGroups.map((g) => {
                  const count = customBackgrounds.filter((b) => b.groupId === g.id).length;
                  const active = activeCustomGroupId === g.id;
                  return (
                    <button
                      key={g.id}
                      type="button"
                      role="tab"
                      aria-selected={active}
                      className="scene-group-chip"
                      onClick={() => {
                        triggerHaptic(6);
                        setActiveCustomGroupId(g.id);
                      }}
                    >
                      <span>{g.name}</span>
                      <span className="scene-group-count">{count}</span>
                    </button>
                  );
                })}
                <button
                  type="button"
                  className="scene-group-chip add"
                  onClick={() => {
                    triggerHaptic(6);
                    setNewGroupOpen((v) => !v);
                  }}
                >
                  <FolderPlus size={13} />
                  <span>{t("scene.newGroupBtn")}</span>
                </button>
              </div>

              {activeCustomGroupId !== DEFAULT_CUSTOM_GROUP_ID && (
                <button
                  type="button"
                  className="scene-group-delete-btn"
                  onClick={() => {
                    triggerHaptic(10);
                    const name = selectedCustomGroupName;
                    void deleteCustomGroup(activeCustomGroupId).then(() => {
                      showToast(t("scene.groupDeleted", { name }));
                    });
                  }}
                >
                  <Trash2 size={12} />
                  <span>{t("scene.deleteGroupBtn")}</span>
                </button>
              )}
            </div>

            {newGroupOpen && (
              <form className="scene-new-group-form" onSubmit={handleCreateGroup}>
                <input
                  type="text"
                  className="scene-new-group-input"
                  value={newGroupName}
                  maxLength={28}
                  autoFocus
                  placeholder={t("scene.newGroupPlaceholder")}
                  onChange={(e) => setNewGroupName(e.target.value)}
                />
                <button
                  type="submit"
                  className="scene-new-group-submit"
                  disabled={!newGroupName.trim()}
                >
                  {t("scene.newGroupCreate")}
                </button>
                <button
                  type="button"
                  className="scene-new-group-cancel"
                  onClick={() => {
                    setNewGroupOpen(false);
                    setNewGroupName("");
                  }}
                >
                  {t("scene.newGroupCancel")}
                </button>
              </form>
            )}

            <input
              ref={fileInputRef}
              type="file"
              accept="image/*"
              multiple
              hidden
              onChange={handleFileChange}
            />
            <button
              type="button"
              className="scene-upload-dropzone"
              data-dragging={draggingOver}
              disabled={uploading}
              onClick={() => fileInputRef.current?.click()}
              onDragOver={(e) => {
                e.preventDefault();
                setDraggingOver(true);
              }}
              onDragLeave={() => setDraggingOver(false)}
              onDrop={handleDrop}
            >
              <span className="scene-auto-icon">
                <ImagePlus size={18} />
              </span>
              <div className="scene-auto-copy">
                <strong>
                  {uploading
                    ? t("scene.uploading")
                    : t("scene.uploadTitle", { group: selectedCustomGroupName })}
                </strong>
                <span>{t("scene.uploadDesc")}</span>
              </div>
            </button>

            {groupBackgrounds.length > 1 && (
              <div className="scene-custom-modes">
                <button
                  type="button"
                  className="scene-auto-row"
                  data-active={isGroupPerScreenActive}
                  onClick={() =>
                    pickScene(
                      `custom-screen:${activeCustomGroupId}`,
                      t("scene.variedTitle"),
                      "custom",
                    )
                  }
                >
                  <span className="scene-auto-icon">
                    <Shuffle size={16} />
                  </span>
                  <div className="scene-auto-copy">
                    <strong>{t("scene.variedTitle")}</strong>
                    <span>{t("scene.customAutoHint")}</span>
                  </div>
                  {isGroupPerScreenActive && (
                    <span className="scene-card-check inline" aria-hidden="true">
                      <Check size={13} />
                    </span>
                  )}
                </button>

                <div className="scene-slide-block" data-active={isGroupSlideActive}>
                  <button
                    type="button"
                    className="scene-auto-row scene-slide-trigger"
                    data-active={isGroupSlideActive}
                    onClick={() =>
                      pickScene(
                        `custom-slide:${activeCustomGroupId}`,
                        t("scene.slideTitle"),
                        "custom",
                      )
                    }
                  >
                    <span className="scene-auto-icon">
                      <PlayCircle size={16} />
                    </span>
                    <div className="scene-auto-copy">
                      <strong>{t("scene.slideTitle")}</strong>
                      <span>{t("scene.slideHint")}</span>
                    </div>
                    {isGroupSlideActive && (
                      <span className="scene-card-check inline" aria-hidden="true">
                        <Check size={13} />
                      </span>
                    )}
                  </button>
                  {isGroupSlideActive && (
                    <div className="scene-slide-intervals">
                      {SLIDE_INTERVAL_OPTIONS.map((secs) => (
                        <button
                          key={secs}
                          type="button"
                          className="scene-interval-pill"
                          aria-pressed={customSlideIntervalSec === secs}
                          onClick={() => {
                            triggerHaptic(6);
                            setCustomSlideIntervalSec(secs);
                          }}
                        >
                          {t("scene.slideIntervalLabel", { secs })}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            )}

            {groupBackgrounds.length > 0 ? (
              <div className="scene-grid">
                {groupBackgrounds.map((bg) => {
                  const idKey: PixelSceneId = `custom:${bg.id}`;
                  const active = pixelScene === idKey;
                  return (
                    <div key={bg.id} className="scene-card-wrap" data-active={active}>
                      <button
                        type="button"
                        className="scene-card-main"
                        onClick={() => pickScene(idKey, bg.name, "custom")}
                      >
                        <div className="scene-card-preview">
                          <PixelArtBackdrop
                            scene={idKey}
                            theme="custom"
                            customSrc={bg.url}
                            opacity={sceneOpacity}
                            preview
                          />
                          {active && (
                            <span className="scene-card-check" aria-hidden="true">
                              <Check size={13} />
                            </span>
                          )}
                        </div>
                        <strong>{bg.name}</strong>
                      </button>
                      <button
                        type="button"
                        className="scene-card-delete"
                        aria-label={t("scene.deleteAria", { name: bg.name })}
                        onClick={() => {
                          triggerHaptic(8);
                          void removeCustomBackground(bg.id).then(() => {
                            showToast(t("scene.deletedToast"));
                          });
                        }}
                      >
                        <Trash2 size={13} />
                      </button>
                    </div>
                  );
                })}
              </div>
            ) : (
              <p className="scene-custom-empty">{t("scene.uploadEmpty")}</p>
            )}
          </>
        ) : (
          <>
            <button
              type="button"
              className="scene-auto-row"
              data-active={pixelScene === "auto" && sceneTheme === activeTab}
              onClick={() => pickScene("auto", t("scene.variedTitle"), activeTab)}
            >
              <span className="scene-auto-icon">
                <Shuffle size={16} />
              </span>
              <div className="scene-auto-copy">
                <strong>{t("scene.variedTitle")}</strong>
                <span>{group.autoHint}</span>
              </div>
              {pixelScene === "auto" && sceneTheme === activeTab && (
                <span className="scene-card-check inline" aria-hidden="true">
                  <Check size={13} />
                </span>
              )}
            </button>

            <div className="scene-grid">
              {group.scenes.map((sc) => {
                const active = pixelScene === sc.id;
                return (
                  <button
                    key={sc.id}
                    type="button"
                    className="scene-card"
                    data-active={active}
                    onClick={() => pickScene(sc.id, sc.title, activeTab)}
                  >
                    <div className="scene-card-preview">
                      <PixelArtBackdrop
                        scene={sc.id}
                        theme={activeTab}
                        opacity={sceneOpacity}
                        preview
                      />
                      {active && (
                        <span className="scene-card-check" aria-hidden="true">
                          <Check size={13} />
                        </span>
                      )}
                    </div>
                    <strong>{sc.title}</strong>
                    <span>{sc.subtitle}</span>
                  </button>
                );
              })}
            </div>
          </>
        )}

        <div className="scene-intensity-bar scene-opacity-control">
          <div className="scene-opacity-head">
            <span className="hw-engraved-label">{t("scene.opacityLabel")}</span>
            <strong className="tabular-num">{sceneOpacity}%</strong>
          </div>
          <div className="scene-opacity-slider-row">
            <span className="scene-opacity-end">{t("scene.opacityLow")}</span>
            <input
              type="range"
              className="spotmel-slider"
              min={0}
              max={100}
              step={1}
              value={sceneOpacity}
              aria-label={t("scene.opacityAria")}
              style={{ "--slider-progress": `${sceneOpacity}%` } as CSSProperties}
              onChange={(e) => setSceneOpacity(Number(e.target.value))}
            />
            <span className="scene-opacity-end">{t("scene.opacityHigh")}</span>
          </div>
        </div>
      </div>
    </div>
  );
}
