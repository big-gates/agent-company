import { DragOverlay } from "@dnd-kit/core";

interface DashboardCanvasControlsProps {
  activeDragId: string | null;
  decreaseZoom: () => void;
  increaseZoom: () => void;
  resetCanvasView: () => void;
  zoom: number;
}

export function DashboardCanvasControls({
  activeDragId,
  decreaseZoom,
  increaseZoom,
  resetCanvasView,
  zoom,
}: DashboardCanvasControlsProps) {
  return (
    <>
      <div className="canvas-controls">
        <div className="zoom-indicator">{Math.round(zoom * 100)}%</div>
        <button className="button secondary" style={{ padding: "4px 8px" }} onClick={increaseZoom}>
          +
        </button>
        <button className="button secondary" style={{ padding: "4px 8px" }} onClick={decreaseZoom}>
          -
        </button>
        <button className="button secondary" style={{ padding: "4px 8px" }} onClick={resetCanvasView}>
          초기화
        </button>
      </div>

      <DragOverlay zIndex={9999}>
        {activeDragId ? (
          <div
            style={{
              width: "80px",
              height: "80px",
              borderRadius: "20px",
              background: "rgba(129, 140, 248, 0.5)",
              border: "2px solid #818cf8",
              boxShadow: "0 0 40px rgba(129, 140, 248, 0.8)",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              backdropFilter: "blur(12px)",
              cursor: "grabbing",
            }}
          >
            <span style={{ fontSize: "40px" }}>👤</span>
          </div>
        ) : null}
      </DragOverlay>
    </>
  );
}
