// Reads the 3D models of Fleetyards, packed with Draco or meshopt, with their pictures.
import { TextureLoader } from "three";
import dracoJs from "three/examples/jsm/libs/draco/gltf/draco_wasm_wrapper.js?url";
import dracoWasm from "three/examples/jsm/libs/draco/gltf/draco_decoder.wasm?url";
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js";
import { DRACOLoader } from "three/examples/jsm/loaders/DRACOLoader.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";

let loader: GLTFLoader | null = null;
export const gltf = () =>
  (loader ??= new GLTFLoader()
    .setDRACOLoader(new DRACOLoader().setWorkerLimit(2).setDecoderPath({ js: dracoJs, wasm: dracoWasm }))
    .setMeshoptDecoder(MeshoptDecoder)
    // Chrome would fetch the pictures in a model, which the content security policy refuses.
    .register((parser) => {
      parser.textureLoader = new TextureLoader(parser.options.manager);
      return { name: "FY_image_element_textures" };
    }));
