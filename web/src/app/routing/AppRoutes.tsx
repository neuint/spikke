import { lazyLoad, ROUTES } from '@core';
import type { FC } from 'react';
import { Navigate, Route, Routes } from 'react-router-dom';

const Machine = lazyLoad(() => import('@pages/Machine'));
const Network = lazyLoad(() => import('@pages/Network'));
const Bytes = lazyLoad(() => import('@pages/Bytes'));

export const AppRoutes: FC = () => (
  <Routes>
    <Route path={ROUTES.MACHINE} element={<Machine />} />
    <Route path={ROUTES.NETWORK} element={<Network />} />
    <Route path={ROUTES.BYTES} element={<Bytes />} />
    <Route path="*" element={<Navigate to={ROUTES.MACHINE} replace />} />
  </Routes>
);
