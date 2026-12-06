import { decodeTextureMip, type TextureRecord } from "../formats/dxt.js";
import type { FontAtlas } from "../formats/fonts.js";
import { decodePcgEntryRgba, type PcgEntry } from "../formats/pcg.js";
import { FrameStats } from "./frameStats.js";

/** The texture unit uploads bind on: past the units the shaders sample (0 to 2), within WebGL2's minimum of 16. */
const UPLOAD_TEXTURE_UNIT = 15;

type GLResource = WebGLBuffer | WebGLVertexArrayObject | WebGLProgram | WebGLTexture;

/** Shared owner for the renderers' WebGL resources. */
export class GlContext {
  readonly gl: WebGL2RenderingContext;
  readonly s3tc: WEBGL_compressed_texture_s3tc | null;
  private readonly resources = new Map<GLResource, () => void>();
  private disposed = false;
  /** The program last bound through {@link useProgram}, tracked in JS so counting needs no GL query. */
  private boundProgram: WebGLProgram | null = null;

  constructor(canvas: HTMLCanvasElement | OffscreenCanvas, readonly stats: FrameStats = new FrameStats()) {
    const gl = canvas.getContext("webgl2", {
      alpha: false, antialias: true, depth: true, powerPreference: "high-performance",
    }) as WebGL2RenderingContext | null;
    if (!gl) throw new Error("WebGL2 is unavailable");
    this.gl = gl;
    this.s3tc = gl.getExtension("WEBGL_compressed_texture_s3tc");
  }

  private own<T extends GLResource>(resource: T | null, destroy: (value: T) => void): T {
    if (!resource) throw new Error("Could not allocate a WebGL resource");
    if (this.disposed) {
      destroy(resource);
      throw new Error("WebGL context owner has been disposed");
    }
    this.resources.set(resource, () => destroy(resource));
    return resource;
  }

  createBuffer(): WebGLBuffer {
    return this.own(this.gl.createBuffer(), value => this.gl.deleteBuffer(value));
  }

  createVertexArray(): WebGLVertexArrayObject {
    return this.own(this.gl.createVertexArray(), value => this.gl.deleteVertexArray(value));
  }

  release(resource: GLResource): void {
    this.resources.get(resource)?.();
    this.resources.delete(resource);
  }

  dispose(): void {
    for (const destroy of this.resources.values()) destroy();
    this.resources.clear();
    this.disposed = true;
  }

  /**
   * The viewport and scissor box last set through {@link viewport} and {@link scissor}, read from GL once. Tracking
   * them here lets a renderer save and restore them without `getParameter`, which allocates a new array per call.
   */
  private viewportBox: Int32Array | null = null;
  private scissorBox: Int32Array | null = null;

  /** `gl.viewport`, tracked for {@link currentViewport}. */
  viewport(x: GLint, y: GLint, width: GLsizei, height: GLsizei): void {
    const box = this.currentViewport();
    box[0] = x;
    box[1] = y;
    box[2] = width;
    box[3] = height;
    this.gl.viewport(x, y, width, height);
  }

  /** `gl.scissor`, tracked for {@link currentScissor}. */
  scissor(x: GLint, y: GLint, width: GLsizei, height: GLsizei): void {
    const box = this.currentScissor();
    box[0] = x;
    box[1] = y;
    box[2] = width;
    box[3] = height;
    this.gl.scissor(x, y, width, height);
  }

  /** The current viewport [x, y, width, height]: a live view, valid until the next {@link viewport} call. */
  currentViewport(): Int32Array {
    return this.viewportBox ??= Int32Array.from(this.gl.getParameter(this.gl.VIEWPORT) as Int32Array);
  }

  /** The current scissor box [x, y, width, height]: a live view, valid until the next {@link scissor} call. */
  currentScissor(): Int32Array {
    return this.scissorBox ??= Int32Array.from(this.gl.getParameter(this.gl.SCISSOR_BOX) as Int32Array);
  }

  /** `gl.useProgram`, counting a program switch when the program changes. */
  useProgram(program: WebGLProgram | null): void {
    if (program !== this.boundProgram) {
      this.stats.programSwitches++;
      this.boundProgram = program;
    }
    this.gl.useProgram(program);
  }

  /** `gl.drawArrays`, counted as one draw call. */
  drawArrays(mode: GLenum, first: GLint, count: GLsizei): void {
    this.gl.drawArrays(mode, first, count);
    this.countDraw(mode, count);
  }

  /** `gl.drawElements`, counted as one draw call. */
  drawElements(mode: GLenum, count: GLsizei, type: GLenum, offset: GLintptr): void {
    this.gl.drawElements(mode, count, type, offset);
    this.countDraw(mode, count);
  }

  /** `gl.bufferData` with a data view, counted as one buffer upload of its byte length. */
  bufferData(target: GLenum, data: ArrayBufferView, usage: GLenum): void {
    this.gl.bufferData(target, data, usage);
    this.stats.bufferUploads++;
    this.stats.bufferUploadBytes += data.byteLength;
  }

  /**
   * Upload `first` followed by `second` into the bound buffer without building a joined copy, counted as one buffer
   * upload of their combined byte length.
   */
  bufferParts(target: GLenum, first: Float32Array | Uint32Array, second: Float32Array | Uint32Array | undefined, usage: GLenum): void {
    if (!second?.length) {
      this.bufferData(target, first, usage);
      return;
    }
    const gl = this.gl;
    gl.bufferData(target, first.byteLength + second.byteLength, usage);
    gl.bufferSubData(target, 0, first);
    gl.bufferSubData(target, first.byteLength, second);
    this.stats.bufferUploads++;
    this.stats.bufferUploadBytes += first.byteLength + second.byteLength;
  }

  private countDraw(mode: GLenum, count: number): void {
    const gl = this.gl;
    const stats = this.stats;
    stats.drawCalls++;
    if (mode === gl.TRIANGLES) stats.triangles += Math.floor(count / 3);
    else if (mode === gl.TRIANGLE_STRIP || mode === gl.TRIANGLE_FAN) stats.triangles += Math.max(0, count - 2);
  }

  private countTextureUpload(bytes: number): void {
    this.stats.textureUploads++;
    this.stats.textureUploadBytes += bytes;
  }

  createProgram(vertexSource: string, fragmentSource: string): WebGLProgram {
    const gl = this.gl;
    // Each status query waits for the GPU process, so the shaders' compile status is read only when the link fails.
    const compile = (stage: number, source: string): WebGLShader => {
      const shader = gl.createShader(stage);
      if (!shader) throw new Error("Could not allocate a WebGL shader");
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      return shader;
    };
    const compileError = (shader: WebGLShader, stage: number): Error | undefined => gl.getShaderParameter(shader, gl.COMPILE_STATUS)
      ? undefined
      : new Error(`GLSL ${stage === gl.VERTEX_SHADER ? "vertex" : "fragment"} compilation failed: ${gl.getShaderInfoLog(shader)}`);

    const vertex = compile(gl.VERTEX_SHADER, vertexSource);
    let fragment: WebGLShader | undefined;
    let program: WebGLProgram | undefined;
    try {
      fragment = compile(gl.FRAGMENT_SHADER, fragmentSource);
      program = this.own(gl.createProgram(), value => {
        // Every program is bound through useProgram, so the tracked binding is GL's.
        if (this.boundProgram === value) {
          gl.useProgram(null);
          this.boundProgram = null;
        }
        gl.deleteProgram(value);
      });
      gl.attachShader(program, vertex);
      gl.attachShader(program, fragment);
      gl.linkProgram(program);
      if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
        throw compileError(vertex, gl.VERTEX_SHADER) ?? compileError(fragment, gl.FRAGMENT_SHADER)
          ?? new Error(`GLSL program link failed: ${gl.getProgramInfoLog(program)}`);
      }
      gl.detachShader(program, vertex);
      gl.detachShader(program, fragment);
      return program;
    } catch (error) {
      if (program) this.release(program);
      throw error;
    } finally {
      gl.deleteShader(vertex);
      if (fragment) gl.deleteShader(fragment);
    }
  }

  /** Whether the unpack state uploads need (no pixel unpack buffer, tightly packed rows) has been set. */
  private unpackReady = false;

  /**
   * Create a texture and write it with `write`. Only this class sets unpack state or binds a pixel unpack buffer, so
   * the state is set once, and textures are bound on their own unit ({@link UPLOAD_TEXTURE_UNIT}, sampled by no
   * shader) so no unit's binding changes: saving and restoring that state with `getParameter` waited on the GPU
   * process six times per texture.
   */
  private upload(levels: number, repeat: boolean, nearest: boolean, write: () => void): WebGLTexture {
    const gl = this.gl;
    const texture = this.own(gl.createTexture(), value => gl.deleteTexture(value));
    try {
      if (!this.unpackReady) {
        gl.bindBuffer(gl.PIXEL_UNPACK_BUFFER, null);
        gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
        gl.pixelStorei(gl.UNPACK_ROW_LENGTH, 0);
        gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, 0);
        gl.pixelStorei(gl.UNPACK_SKIP_ROWS, 0);
        this.unpackReady = true;
      }
      gl.activeTexture(gl.TEXTURE0 + UPLOAD_TEXTURE_UNIT);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      const wrap = repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE;
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAX_LEVEL, levels - 1);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, nearest ? gl.NEAREST : gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER,
        levels > 1 ? gl.LINEAR_MIPMAP_LINEAR : nearest ? gl.NEAREST : gl.LINEAR);
      write();
      return texture;
    } catch (error) {
      this.release(texture);
      throw error;
    } finally {
      // The renderers select their unit before each bind and leave unit 0 active.
      gl.activeTexture(gl.TEXTURE0);
    }
  }

  uploadTexture(record: TextureRecord): WebGLTexture | null {
    if (record.kind === "reference") return null;
    const gl = this.gl;
    const extension = this.s3tc;
    // The extension requires block-aligned top-level dimensions.
    const top = record.mips[0];
    if (!top) throw new Error(`Texture ${record.name} has no mip levels`);
    const isCompressedStorage = record.storage === "dxt1" || record.storage === "dxt3";
    const compressed = extension && isCompressedStorage && top.width % 4 === 0 && top.height % 4 === 0
      && record.mips.every(({ width, height }) => (width <= 2 || width % 4 === 0) && (height <= 2 || height % 4 === 0));
    return this.upload(record.mips.length, (record.flags & 0x200) === 0, false, () => {
      record.mips.forEach(({ width, height, data }, level) => {
        if (compressed) {
          const format = record.storage === "dxt3" ? extension.COMPRESSED_RGBA_S3TC_DXT3_EXT
            : extension.COMPRESSED_RGBA_S3TC_DXT1_EXT;
          gl.compressedTexImage2D(gl.TEXTURE_2D, level, format, width, height, 0, data);
          this.countTextureUpload(data.byteLength);
        } else {
          this.writeRgba(level, width, height, decodeTextureMip(record, level));
        }
      });
    });
  }

  private writeRgba(level: number, width: number, height: number, rgba: Uint8Array): void {
    const gl = this.gl;
    gl.texImage2D(gl.TEXTURE_2D, level, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
    this.countTextureUpload(rgba.byteLength);
  }

  uploadRgba(width: number, height: number, rgba: Uint8Array, nearest = false): WebGLTexture {
    return this.upload(1, false, nearest, () => this.writeRgba(0, width, height, rgba));
  }

  uploadPcg(entry: PcgEntry): WebGLTexture {
    const rgba = decodePcgEntryRgba(entry);
    const width = entry.payloadWidth ?? entry.storedWidth;
    const height = entry.payloadHeight ?? entry.storedHeight;
    if (width === entry.storedWidth && height === entry.storedHeight) {
      return this.uploadRgba(entry.storedWidth, entry.storedHeight, rgba);
    }
    // A cropped entry keeps only the texels that can be sampled: allocate the stored size (zero-filled, so its
    // UVs stay logical / stored) and write the kept region into its top-left corner.
    const gl = this.gl;
    return this.upload(1, false, false, () => {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, entry.storedWidth, entry.storedHeight, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
      this.countTextureUpload(rgba.byteLength);
    });
  }

  uploadFont(atlas: FontAtlas): WebGLTexture {
    return this.uploadRgba(atlas.width, atlas.height, atlas.rgba, true);
  }
}
