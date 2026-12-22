/**
 * NativeComponentNodeController - NodeController implementation for native component rendering
 * Follows official ArkWeb same-level rendering pattern
 */
import { BuilderNode, FrameNode, NodeController, NodeRenderType } from '@kit.ArkUI';
import { NativeComponentRecord, NativeComponentValue, nativeComponentError } from './NativeComponentTypes';

/**
 * Parameters for component rendering
 */
export class NativeComponentParams {
  width: number = 0;
  height: number = 0;
  componentId: string = '';
  componentType: string = '';
  props: NativeComponentRecord = new NativeComponentRecord();
}

/**
 * Parameters for NodeController initialization
 */
export class NodeControllerParams {
  surfaceId: string = '';
  type: string = '';
  renderType: NodeRenderType = NodeRenderType.RENDER_TYPE_DISPLAY;
  embedId: string = '';
  x: number = 0;
  y: number = 0;
  width: number = 0;
  height: number = 0;
  componentId: string = '';
  props: NativeComponentRecord = new NativeComponentRecord();
}

/**
 * Parameters for updating render options without rebuilding.
 * Keep this as an explicitly-declared type to satisfy ArkTS lint rules.
 */
export class NativeComponentClip {
  x: number = 0;
  y: number = 0;
  width: number = 0;
  height: number = 0;
}

export class NodeControllerUpdateParams {
  clip?: NativeComponentClip;
  x?: number;
  y?: number;
  width?: number;
  height?: number;
  props?: NativeComponentRecord;
}

/**
 * Builder function type for creating components
 */
export type NativeComponentBuilder = (params: NativeComponentParams) => void;

/**
 * Registry of component builders
 */
const componentBuilders: Map<string, WrappedBuilder<[NativeComponentParams]>> = new Map();

/**
 * Register a component builder for a type
 */
export function registerNativeComponentBuilder(type: string, builder: WrappedBuilder<[NativeComponentParams]>): void {
  componentBuilders.set(type, builder);
}

/**
 * NativeComponentNodeController - Controls rendering of native components in WebView
 */
export class NativeComponentNodeController extends NodeController {
  private rootNode: BuilderNode<[NativeComponentParams]> | null = null;
  private embedId: string = '';
  private surfaceId: string = '';
  private renderType: NodeRenderType = NodeRenderType.RENDER_TYPE_DISPLAY;
  private componentClip?: NativeComponentClip;

  getClip(): NativeComponentClip | undefined { return this.componentClip; }

  private componentX: number = 0;
  private componentY: number = 0;
  private componentWidth: number = 0;
  private componentHeight: number = 0;
  private componentType: string = '';
  private componentId: string = '';
  private props: NativeComponentRecord = new NativeComponentRecord();

  /**
   * Set render options from embed lifecycle event
   */
  setRenderOption(params: NodeControllerParams): void {
    this.surfaceId = params.surfaceId;
    this.renderType = params.renderType;
    this.embedId = params.embedId;
    this.componentX = params.x;
    this.componentY = params.y;
    this.componentWidth = params.width;
    this.componentHeight = params.height;
    this.componentType = params.type;
    this.componentId = params.componentId;
    this.props = params.props;
  }

  /**
   * Update render options without rebuilding the node
   * Keeps the XComponent surface alive while refreshing layout/props
   */
  updateRenderOption(params: NodeControllerUpdateParams): void {
    if (params.clip !== undefined) this.componentClip = params.clip;
    if (params.x !== undefined) {
      this.componentX = params.x;
    }
    if (params.y !== undefined) {
      this.componentY = params.y;
    }
    if (params.width !== undefined) {
      this.componentWidth = params.width;
    }
    if (params.height !== undefined) {
      this.componentHeight = params.height;
    }
    if (params.props !== undefined) {
      const incomingProps = params.props || new NativeComponentRecord();
      const nextProps = new NativeComponentRecord();
      this.props.forEach((key: string, value: NativeComponentValue) => {
        nextProps.set(key, value);
      });

      // __clearProps is an edge-trigger signal from web -> native.
      // Consume it during merge and avoid persisting stale clear flags.
      const clearRaw = incomingProps.get('__clearProps');
      if (Array.isArray(clearRaw)) {
        for (const item of clearRaw as NativeComponentValue[]) {
          if (typeof item === 'string' && item.length > 0) {
            nextProps.delete(item);
          }
        }
      }
      nextProps.delete('__clearProps');

      incomingProps.forEach((key: string, value: NativeComponentValue) => {
        if (key === '__clearProps') {
          return;
        }
        nextProps.set(key, value);
      });
      this.props = nextProps;
    }

    // Push updated params into the builder without recreating the node.
    if (this.rootNode) {
      const updated = new NativeComponentParams();
      updated.width = this.componentWidth;
      updated.height = this.componentHeight;
      updated.componentId = this.componentId;
      updated.componentType = this.componentType;
      updated.props = this.props;
      this.rootNode.update(updated);
    }
  }

  /**
   * Create the node tree; an existing rootNode is reused so its surfaces survive.
   */
  makeNode(uiContext: UIContext): FrameNode | null {
    if (this.rootNode) {
      const frameNode = this.rootNode.getFrameNode();
      return frameNode;
    }

    const builder = componentBuilders.get(this.componentType);
    if (!builder) {
      nativeComponentError(`No builder registered for type: ${this.componentType}`);
      return null;
    }

    this.rootNode = new BuilderNode(uiContext, {
      surfaceId: this.surfaceId,
      type: this.renderType
    });

    const initialParams = new NativeComponentParams();
    initialParams.width = this.componentWidth;
    initialParams.height = this.componentHeight;
    initialParams.componentId = this.componentId;
    initialParams.componentType = this.componentType;
    initialParams.props = this.props;
    this.rootNode.build(builder, initialParams);

    return this.rootNode.getFrameNode();
  }

  /**
   * Set builder node (for cleanup)
   */
  setBuilderNode(rootNode: BuilderNode<NativeComponentParams[]> | null): void {
    this.rootNode = rootNode;
  }

  /**
   * Get current builder node
   */
  getBuilderNode(): BuilderNode<[NativeComponentParams]> | null {
    return this.rootNode;
  }

  /**
   * Update node with new parameters
   */
  updateNode(arg: object): void {
    this.rootNode?.update(arg);
  }

  /**
   * Get embed ID
   */
  getEmbedId(): string {
    return this.embedId;
  }

  /**
   * Get component ID
   */
  getComponentId(): string {
    return this.componentId;
  }

  /**
   * Get component type (e.g. textarea.native)
   */
  getComponentType(): string {
    return this.componentType;
  }

  /**
   * Get component width (in vp)
   */
  getWidth(): number {
    return this.componentWidth;
  }

  /**
   * Get current component x (in vp)
   */
  getX(): number {
    return this.componentX;
  }

  /**
   * Get current component y (in vp)
   */
  getY(): number {
    return this.componentY;
  }

  /**
   * Get component height (in vp)
   */
  getHeight(): number {
    return this.componentHeight;
  }

  /**
   * Get corner radius from props
   */
  getCornerRadius(): number {
    const cornerRadius = this.props.get('cornerRadius');
    return (typeof cornerRadius === 'number') ? cornerRadius : 0;
  }

  /**
   * Post touch event to the node
   */
  postEvent(event: TouchEvent | undefined): boolean {
    return this.rootNode?.postTouchEvent(event) as boolean;
  }
}
