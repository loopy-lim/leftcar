const path = require('node:path');
const { getDefaultConfig, mergeConfig } = require('@react-native/metro-config');

const appRoot = __dirname;
const hostSrc = path.resolve(appRoot, '../src');
const uiTokens = path.resolve(appRoot, '../../../packages/ui-tokens');

const config = {
  watchFolders: [hostSrc, uiTokens],
  resolver: {
    nodeModulesPaths: [path.join(appRoot, 'node_modules')],
    disableHierarchicalLookup: true,
    unstable_enablePackageExports: true,
    extraNodeModules: {
      '@leftcar/ui-tokens': uiTokens,
    },
  },
};

module.exports = mergeConfig(getDefaultConfig(appRoot), config);
